//! TFM2 Esports Names
//!
//! 1. Escaneia a database do save (times + ligas/torneios) e grava em
//!    %APPDATA%\TFM2EsportsNames\ para o editor (TFM2NamesEditor.exe) ler.
//! 2. Tags de time nos nicks ("CLD Player") SÓ durante a partida.
//! 3. Renomeia campeonatos (KR DIV 1 -> LCK, Masters -> MSI, ...).
//!
//! Todo o código foi escrito pelo Claude Opus (IA da Anthropic).
//!
//! Compila contra o SDK real (mod-api-stable, ABI 13 / jogo 0.8.0).
//! Linhas marcadas com `// VERIFICAR` dependem de caminho de JSON ou de
//! comportamento do jogo que só o dump do F9 (probe.txt) confirma.

mod core;

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use mod_api_stable::{
    declare_stable_mod, ClientSceneKindV1, CommandResultV1, RecordKindV1, SimOriginKindV1, StableClient,
    StableCommand, StableExtension, StableHost, StableMatchHook, StableMod, StableServerCtx,
    StableServerExtension, StableSim,
};

use crate::core::*;

// ================================================================ registro

fn init(_host: &StableHost) -> StableMod {
    log_line("==== tfm2_esports_names init");
    let mut decl = StableMod::new(MOD_ID);
    decl.set_extension(Client::default());
    decl.set_server_extension(Server::default());
    decl.set_match_hook(KillWatcher::default());
    decl
}

// ================================================================ abates (match hook)
//
// A mensagem central "{Killer} has slain {Killed}!" é um label com chave i18n; o
// jogo preenche os nomes por dentro e o mod não enxerga esses argumentos. Então o
// hook só LÊ o kill log da simulação que está na tela (time + rota de quem matou e
// de quem morreu) e o cliente monta o texto com os nomes já marcados.

/// Um abate do kill log da simulação.
#[derive(Clone, Copy, Debug, PartialEq)]
struct KillEntry {
    tick: usize,
    killer_team: usize,
    killer_lane: u32,
    killed_lane: u32,
}

/// Todos os abates da partida na tela, em ordem. A simulação roda À FRENTE do
/// que é mostrado (no teste, a 1ª mensagem na tela já era a 15ª kill da
/// simulação), então o cliente escolhe o abate pelo relógio da tela.
static KILLS: Mutex<Vec<KillEntry>> = Mutex::new(Vec::new());
/// Maior tick já simulado (para o log de diagnóstico).
static SIM_TICK: Mutex<usize> = Mutex::new(0);

#[derive(Default)]
struct KillWatcher {
    /// (quantidade, último abate) da última leitura: o kill log só é relido
    /// inteiro quando muda. Reler todo tick deixava "simular o resto" ~3 s mais lento.
    last: Mutex<Option<(usize, usize, usize, u32, u32)>>,
}

fn is_screen_sim(sim: &StableSim<'_>) -> bool {
    sim.sim_origin().map_or(false, |o| {
        matches!(
            SimOriginKindV1::from_code(o.kind),
            Some(SimOriginKindV1::ClientMatchView) | Some(SimOriginKindV1::ClientSpectate)
        )
    })
}

impl StableMatchHook for KillWatcher {
    fn on_match_start(&self, sim: &mut StableSim<'_>) {
        if is_screen_sim(sim) {
            lock_or_inner(&KILLS).clear();
            *lock_or_inner(&SIM_TICK) = 0;
            *lock_or_inner(&self.last) = None;
        }
    }

    fn on_match_tick(&self, sim: &mut StableSim<'_>, _rng_seed: u64) {
        if !is_screen_sim(sim) {
            return;
        }
        *lock_or_inner(&SIM_TICK) = sim.tick();
        // O kill log guarda só os últimos abates; copia os que ainda não temos,
        // mas só quando a quantidade ou o último abate mudou (2 chamadas por tick).
        let count = sim.kill_log_count();
        if count == 0 {
            return;
        }
        let Some(lastk) = sim.kill_log_at(count - 1) else { return };
        let sig = (count, lastk.tick, lastk.killer_team, lastk.killer_position, lastk.killed_position);
        {
            let mut last = lock_or_inner(&self.last);
            if *last == Some(sig) {
                return;
            }
            *last = Some(sig);
        }
        let mut kills = lock_or_inner(&KILLS);
        for i in 0..count {
            let Some(k) = sim.kill_log_at(i) else { continue };
            let e = KillEntry {
                tick: k.tick,
                killer_team: k.killer_team,
                killer_lane: k.killer_position,
                killed_lane: k.killed_position,
            };
            if !kills.contains(&e) {
                let pos = kills.iter().position(|x| x.tick > e.tick).unwrap_or(kills.len());
                kills.insert(pos, e);
            }
        }
    }
}

/// "03:38" -> 218 s
fn parse_clock(t: &str) -> Option<usize> {
    let (m, s) = t.trim().split_once(':')?;
    Some(m.trim().parse::<usize>().ok()? * 60 + s.trim().parse::<usize>().ok()?)
}

/// Abate que a tela está mostrando: o mais recente até o segundo atual do relógio.
fn kill_for_screen(ctx: &mut StableClient<'_>) -> Option<(KillEntry, usize, Option<usize>)> {
    let kills = lock_or_inner(&KILLS);
    let secs = ctx.ui_text("ingame.header.game_time.value").and_then(|t| parse_clock(&t));
    let chosen = match secs {
        Some(s) => kills.iter().rev().find(|k| k.tick <= s * 60 + 59).copied(),
        None => kills.last().copied(),
    }?;
    Some((chosen, kills.len(), secs))
}

fn lock_or_inner<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(e) => e.into_inner(),
    }
}

declare_stable_mod!(init);

// ================================================================ config

#[derive(Clone, Copy, PartialEq, Debug)]
enum TagMode {
    /// Reescreve os textos (labels) da tela da partida. Não toca no save.
    Ui,
    /// Renomeia os atletas no servidor ao entrar na partida e restaura ao sair.
    /// NÃO funciona: o jogo copia os nomes ao montar a partida, antes do BP.
    Record,
    /// EXPERIMENTAL, NÃO FUNCIONA (fora do editor): renomeia os atletas no save na
    /// escalação e restaura ao voltar ao gerenciamento. A tela usa uma cópia dos
    /// dados sincronizada com atraso: BP/partida saíram sem tag e o gerenciamento
    /// mostrou as tags depois da partida até o dia avançar.
    Early,
    Off,
}

struct Config {
    tag_mode: TagMode,
    probe_key: String,
    /// leagues=off: devolve os nomes originais das ligas/torneios (guardados no
    /// save em orig_comp_* / orig_full_*). É o "Restaurar" do editor.
    leagues: bool,
}

fn load_config() -> Config {
    let ini = std::fs::read_to_string(data_dir().join("config.ini")).map(|t| parse_ini(&t)).unwrap_or_default();
    let tag_mode = match ini.get("tag_mode").map(|s| s.to_lowercase()).as_deref() {
        Some("record") => TagMode::Record,
        Some("early") => TagMode::Early,
        Some("off") => TagMode::Off,
        _ => TagMode::Ui,
    };
    let probe_key = ini.get("probe_key").cloned().unwrap_or_else(|| "F9".to_string());
    let leagues = !matches!(ini.get("leagues").map(|s| s.to_lowercase()).as_deref(), Some("off"));
    Config { tag_mode, probe_key, leagues }
}

// ================================================================ time do atleta

/// Descobre o time de cada atleta. Confirmado pelo F9 (jogo 0.8.0): o registro
/// do atleta tem `contract: {"InContract": {"team_id": N, ...}}`. Os outros
/// caminhos ficam como reserva para versões futuras.
fn athlete_team_map_client(ctx: &mut StableClient<'_>) -> HashMap<usize, usize> {
    let mut map = HashMap::new();

    // Caminho A: o registro do atleta aponta para o time.
    const ATHLETE_PATHS: &[&str] = &["contract.InContract.team_id", "team_id", "contract.team_id"];
    for aid in ctx.athlete_ids() {
        for p in ATHLETE_PATHS {
            if let Some(tid) = ctx.record_get_i64(RecordKindV1::Athlete, aid, p) {
                if tid >= 0 {
                    map.insert(aid, tid as usize);
                    break;
                }
            }
        }
    }
    if !map.is_empty() {
        return map;
    }

    // Caminho B: o registro do time lista os atletas.
    const TEAM_LISTS: &[&str] = &["athletes", "roster", "players", "squad", "members"];
    for tid in ctx.team_ids() {
        for p in TEAM_LISTS {
            if let Some(json) = ctx.record_get_json(RecordKindV1::Team, tid, p) {
                for aid in parse_id_list(&json) {
                    map.insert(aid, tid);
                }
                break;
            }
        }
    }
    map
}

/// Extrai números de uma lista JSON simples: "[1, 2, 3]" ou "[{\"id\":1},...]".
fn parse_id_list(json: &str) -> Vec<usize> {
    let t = json.trim();
    if !t.starts_with('[') {
        return vec![];
    }
    // Lista de números puros.
    let inner = t.trim_start_matches('[').trim_end_matches(']');
    let nums: Vec<usize> = inner.split(',').filter_map(|s| s.trim().parse().ok()).collect();
    if !nums.is_empty() {
        return nums;
    }
    // Lista de objetos com "id".
    let mut out = vec![];
    for part in t.split("\"id\"").skip(1) {
        let digits: String = part.trim_start_matches([':', ' ']).chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse() {
            out.push(n);
        }
    }
    out
}

// ================================================================ cliente

#[derive(Default)]
struct ClientState {
    in_match: bool,
    /// Modo early: nomes do save estão marcados (da escalação até voltar ao gerenciamento).
    early_active: bool,
    scene: Option<ClientSceneKindV1>,
    last_scan: Option<Instant>,
    last_label_refresh: Option<Instant>,
    last_dynamic_scan: Option<Instant>,
    /// Labels achados nas DYNAMIC_ROOTS na última varredura.
    dynamic_paths: Vec<String>,
    /// Só os labels que contêm nome de jogador da partida (achados na reindexação).
    label_paths: Vec<String>,
    /// nome do time -> [(nome do atleta, tag)], montado ao entrar no BP/partida.
    roster_by_team: HashMap<String, Vec<(String, String)>>,
    /// Os dois times em campo, lidos da própria tela.
    match_teams: Vec<String>,
    /// (nome, tag) só dos atletas desses dois times, nome mais longo primeiro.
    names: Vec<(String, String)>,
    /// texto -> resultado de apply_tags (None = nada a fazer). Guarda os dois
    /// casos: recalcular para todo texto a cada tick travava o BP.
    rewritten: HashMap<String, Option<String>>,
    /// Textos que já são saída nossa (com tag).
    tagged_out: HashSet<String>,
    perf: Perf,
    /// nome do time -> tag
    team_tags: HashMap<String, String>,
    /// chave i18n -> template ("{Killer} has slain {Killed}!"), só os que têm {Killer}/{Killed}.
    kill_templates: HashMap<String, Option<String>>,
    kill_logged_tick: Option<usize>,
    kill_last_set: Option<String>,
    msg_state: Option<String>,
    msg_log_lines: usize,
    probe_down: bool,
    cfg: Option<Config>,
    cfg_at: Option<Instant>,
}

#[derive(Default)]
struct Client {
    st: Mutex<ClientState>,
}

impl StableExtension for Client {
    fn on_init(&self, _ctx: &mut StableClient<'_>) {
        log_line("client on_init");
    }

    fn post_update(&self, ctx: &mut StableClient<'_>, _dt_micros: u64) {
        let mut st = match self.st.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if !ctx.is_in_game() {
            st.in_match = false;
            return;
        }
        let cfg = load_config_cached(&mut st);

        // Sonda F9: despeja cena, registros e árvore de UI num arquivo.
        let down = ctx.key_pressed(&cfg.probe_key);
        if down && !st.probe_down {
            probe_dump(ctx);
        }
        st.probe_down = down;

        // Scan da database a cada 30 s (barato) para o editor.
        if st.last_scan.map_or(true, |t| t.elapsed() > Duration::from_secs(30)) {
            st.last_scan = Some(Instant::now());
            scan_teams(ctx);
        }

        // Entrou/saiu da partida?
        // Confirmado pelo F9: ban/pick = ClientSceneKindV1::Match, partida = ClientSceneKindV1::InGame
        // (o gerenciamento é Main). Tags só nessas duas cenas.
        let scene = ctx.client_scene_kind();
        let now_match = matches!(scene, Some(ClientSceneKindV1::Match) | Some(ClientSceneKindV1::InGame));
        if scene != st.scene {
            // A árvore de UI muda inteira entre BP e partida: reindexa os labels já.
            log_line(&format!("cena: {:?} -> {:?}", st.scene, scene));
            st.scene = scene;
            st.last_label_refresh = None;
        }
        if now_match != st.in_match {
            st.in_match = now_match;
            if now_match {
                log_line("entrou na partida");
                lock_or_inner(&KILLS).clear();
                st.msg_log_lines = 0;
                st.msg_state = None;
                st.roster_by_team = build_rosters(ctx);
                let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
                st.team_tags = st.roster_by_team.keys().map(|t| (t.clone(), tag_for_team(t, &tags))).collect();
                st.match_teams.clear();
                st.names.clear();
                st.rewritten.clear();
                st.tagged_out.clear();
                st.label_paths.clear();
                st.last_label_refresh = None;
                if cfg.tag_mode == TagMode::Record {
                    ctx.send_command("tags_on", b"");
                }
            } else {
                log_line("saiu da partida");
                if cfg.tag_mode == TagMode::Record {
                    ctx.send_command("tags_off", b"");
                }
            }
        }

        // Modo early: liga na escalação, desliga ao voltar ao gerenciamento (ou se o
        // modo for trocado no meio).
        let early_window = cfg.tag_mode == TagMode::Early && in_early_window(scene);
        if early_window != st.early_active {
            st.early_active = early_window;
            if early_window {
                let teams = todays_match_teams(ctx);
                if teams.is_empty() {
                    log_line("modo early: partida de hoje não encontrada; nenhum nome marcado");
                } else {
                    log_line(&format!("modo early: marcando nomes dos times {:?}", teams));
                    let payload: Vec<String> = teams.iter().map(|t| t.to_string()).collect();
                    ctx.send_command("tags_on", payload.join("\n").as_bytes());
                }
            } else {
                // Os times da partida vão junto para a checagem de sujeira no servidor.
                let payload = st.match_teams.join("\n");
                log_line(&format!("modo early: restaurando nomes (times {:?})", st.match_teams));
                ctx.send_command("tags_off", payload.as_bytes());
            }
        }

        if now_match && cfg.tag_mode == TagMode::Ui {
            // Todo frame: são só ~40 (BP) / ~60 (partida) labels e o cache é barato.
            // Se o jogo reescrever o texto a cada frame, assim a tag não pisca.
            rewrite_labels(ctx, &mut st);
        } else if now_match && cfg.tag_mode == TagMode::Early {
            // Os nomes já vêm marcados do save; reescrever daria "EIN EIN Sinatra".
            // Só descobre os times (para a checagem) e troca "Blue/Red Team" nas
            // mensagens de objetivo/torre.
            if st.last_label_refresh.map_or(true, |t| t.elapsed() > Duration::from_millis(2000)) {
                st.last_label_refresh = Some(Instant::now());
                refresh_match_teams_early(ctx, &mut st);
            }
            if matches!(st.scene, Some(ClientSceneKindV1::InGame)) {
                if let Some(key) = ctx.ui_text(KILL_LABEL) {
                    if key.starts_with('#') && (key.contains("match.log.blue_") || key.contains("match.log.red_")) {
                        rewrite_team_message(ctx, &mut st, &key);
                    }
                }
            }
        }
    }
}

/// Cenas em que o modo early mantém os nomes marcados: da escalação até o fim
/// das telas pós-partida (vários sets de uma série não restauram no meio).
fn in_early_window(scene: Option<ClientSceneKindV1>) -> bool {
    use ClientSceneKindV1::*;
    matches!(
        scene,
        Some(Lineup)
            | Some(StadiumEntrance)
            | Some(Match)
            | Some(InGame)
            | Some(MatchResult)
            | Some(LockerRoom)
            | Some(ChampionshipCelebration)
            | Some(AwardsCeremony)
            | Some(SetFeedback)
            | Some(MvpHighlight)
    )
}

/// Times (ids) da(s) partida(s) de HOJE do time do jogador, lidos dos registros
/// MatchNormal/MatchPractice: `date` ("2026-07-21T11:00:00") e `team1`/`team2`
/// (`{"Normal": 42}`; `{"WinnerOf": ...}` ainda não definido é ignorado).
fn todays_match_teams(ctx: &mut StableClient<'_>) -> Vec<usize> {
    let t0 = Instant::now();
    let Some(me) = ctx.player_team_id() else { return vec![] };
    let Some((y, m, d)) = ctx.game_date() else { return vec![] };
    let today = format!("{:04}-{:02}-{:02}", y, m, d);
    let mut teams = vec![];
    let mut matches = 0;
    for kind in [RecordKindV1::MatchPractice, RecordKindV1::MatchNormal] {
        for id in ctx.record_ids(kind) {
            let Some(date) = ctx.record_get_string(kind, id, "date") else { continue };
            if !date.starts_with(&today) {
                continue;
            }
            let t1 = ctx.record_get_i64(kind, id, "team1.Normal");
            let t2 = ctx.record_get_i64(kind, id, "team2.Normal");
            if t1 != Some(me as i64) && t2 != Some(me as i64) {
                continue;
            }
            matches += 1;
            for t in [t1, t2].into_iter().flatten() {
                if t >= 0 && !teams.contains(&(t as usize)) {
                    teams.push(t as usize);
                }
            }
        }
    }
    log_line(&format!(
        "partida de hoje ({}): {} partida(s) do time {}, times {:?} ({} ms)",
        today,
        matches,
        me,
        teams,
        t0.elapsed().as_millis()
    ));
    teams
}

/// No modo early os nomes dos times continuam normais: só registra quais são.
fn refresh_match_teams_early(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    let mut found: Vec<String> = vec![];
    for p in MATCH_TEAM_LABELS {
        if let Some(t) = ctx.ui_text(p) {
            let t = t.trim().to_string();
            if !t.is_empty() && st.team_tags.contains_key(&t) && !found.contains(&t) {
                found.push(t);
            }
        }
    }
    if !found.is_empty() && found != st.match_teams {
        log_line(&format!("times da partida: {:?}", found));
        st.match_teams = found;
    }
}

// Config relida no máximo a cada 2 s (o editor pode mudar enquanto o jogo roda).
fn load_config_cached(st: &mut ClientState) -> Config {
    if st.cfg_at.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
        st.cfg_at = Some(Instant::now());
        st.cfg = Some(load_config());
    }
    match st.cfg.as_ref() {
        Some(c) => Config { tag_mode: c.tag_mode, probe_key: c.probe_key.clone(), leagues: c.leagues },
        None => load_config(),
    }
}

/// Labels onde a tela mostra os dois times da partida (vistos no F9):
/// BP = main.bottom.*_side.name, partida = ingame.header.*_info.team_name.
const MATCH_TEAM_LABELS: &[&str] = &[
    "main.bottom.blue_side.name",
    "main.bottom.red_side.name",
    "ingame.header.blue_info.team_name",
    "ingame.header.red_info.team_name",
];

const SIDES: &[&str] = &["blue", "red"];
const LANES: &[&str] = &["top", "jungle", "mid", "bottom", "support"];

/// Todos os labels que mostram nome de jogador, tirados dos dumps do F9
/// (probe_bp2 / probe_match). Ler caminhos fixos custa ~100 chamadas; varrer a
/// árvore inteira (3–4 mil nós) a cada 2 s travava o BP.
fn fixed_name_paths() -> Vec<String> {
    let mut v = vec![];
    for side in SIDES {
        for n in 0..5 {
            let slot = format!("main.{}_picks.pick_slot_{}", side, n);
            for leaf in ["wait.name", "in_turn.name", "done.name", "popup.header.name"] {
                v.push(format!("{}.{}", slot, leaf));
            }
        }
    }
    for layout in ["wide_data", "center_data"] {
        for lane in LANES {
            for side in SIDES {
                v.push(format!("ingame.{}.camera_buttons.{}.{}_player.text", layout, lane, side));
            }
        }
    }
    for lane in LANES {
        for side in SIDES {
            v.push(format!("ingame.player_detail.data.{}.{}_player.name", lane, side));
        }
    }
    for n in 0..5 {
        v.push(format!("ingame.strategy_info.personal_panel.rows.row{}.name", n));
    }
    for panel in ["left", "right"] {
        for n in 0..10 {
            for k in 0..5 {
                v.push(format!("ingame.strategy_info.team_panel.{}.row{}.split_name{}", panel, n, k));
            }
        }
    }
    v
}

/// Subárvores pequenas e dinâmicas (criadas na hora e removidas depois), varridas
/// por inteiro a cada ~0,25 s. `ingame.kills` = notificação de abate ("X matou Y"),
/// vazia nos dumps do F9 porque só existe por alguns segundos após uma kill (no F9
/// com kill na tela: só imagens). `ingame.center_log` = mensagem central da kill
/// (label com chave i18n `match.log.kill` + imagens dos campeões).
/// `ingame.chat_list` (chat dos jogadores) fica de fora de propósito: o autor quer o
/// chat sem tag.
const DYNAMIC_ROOTS: &[&str] = &["ingame.kills", "ingame.center_log"];
const DYNAMIC_NODE_CAP: usize = 400;

fn collect_labels_small(ctx: &mut StableClient<'_>, path: &str, depth: usize, budget: &mut usize, out: &mut Vec<String>) {
    if depth > 8 {
        return;
    }
    for child in ctx.ui_child_names(path) {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let p = format!("{}.{}", path, child);
        if ctx.ui_runner_name(&p).as_deref() == Some("label") {
            out.push(p.clone());
        }
        collect_labels_small(ctx, &p, depth + 1, budget, out);
    }
}

/// Caminhos cujo id muda (popup "view_detail_<id>" dos botões de câmera).
fn dynamic_name_paths(ctx: &mut StableClient<'_>) -> Vec<String> {
    let mut v = vec![];
    for layout in ["wide_data", "center_data"] {
        for lane in LANES {
            for side in SIDES {
                let base = format!("ingame.{}.camera_buttons.{}.{}_player", layout, lane, side);
                for child in ctx.ui_child_names(&base) {
                    if child.starts_with("view_detail_") {
                        v.push(format!("{}.{}.popup.header.name", base, child));
                    }
                }
            }
        }
    }
    v
}

fn build_rosters(ctx: &mut StableClient<'_>) -> HashMap<String, Vec<(String, String)>> {
    let t0 = Instant::now();
    let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
    let team_of = athlete_team_map_client(ctx);
    let mut team_name: HashMap<usize, String> = HashMap::new();
    for tid in ctx.team_ids() {
        if let Some(name) = ctx.team_name(tid) {
            team_name.insert(tid, name);
        }
    }
    let mut by_team: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut n = 0;
    for aid in ctx.athlete_ids() {
        let (Some(tid), Some(name)) = (team_of.get(&aid), ctx.athlete_name(aid)) else { continue };
        let Some(tname) = team_name.get(tid) else { continue };
        let tag = tag_for_team(tname, &tags);
        by_team.entry(tname.clone()).or_default().push((name, tag));
        n += 1;
    }
    log_line(&format!("elencos montados: {} atletas com time em {} times ({} ms)", n, by_team.len(), t0.elapsed().as_millis()));
    by_team
}

/// Lê os nomes dos dois times na tela e, se mudaram, troca a lista de nomes ativos.
fn refresh_match_teams(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    let mut found: Vec<String> = vec![];
    for p in MATCH_TEAM_LABELS {
        if let Some(t) = ctx.ui_text(p) {
            let t = t.trim().to_string();
            if !t.is_empty() && st.roster_by_team.contains_key(&t) && !found.contains(&t) {
                found.push(t);
            }
        }
    }
    if found.is_empty() || found == st.match_teams {
        return;
    }
    let mut v = vec![];
    for t in &found {
        if let Some(r) = st.roster_by_team.get(t) {
            v.extend(r.iter().cloned());
        }
    }
    log_line(&format!("times da partida: {:?} ({} nomes)", found, v.len()));
    st.match_teams = found;
    st.names = sort_longest_first(v);
    st.rewritten.clear();
    st.tagged_out.clear();
}

/// Resultado de apply_tags com cache. Nunca mexe no nome de um time.
fn tagged_text(st: &mut ClientState, text: &str) -> Option<String> {
    if let Some(r) = st.rewritten.get(text) {
        return r.clone();
    }
    let r = if st.roster_by_team.contains_key(text.trim()) { None } else { apply_tags(text, &st.names) };
    st.rewritten.insert(text.to_string(), r.clone());
    // O texto já marcado também não precisa de nada.
    if let Some(ref n) = r {
        st.rewritten.insert(n.clone(), None);
        st.tagged_out.insert(n.clone());
    }
    r
}

fn rewrite_labels(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    let t0 = Instant::now();
    // A cada 2 s: relê os times em campo e os popups de id dinâmico.
    if st.last_label_refresh.map_or(true, |t| t.elapsed() > Duration::from_millis(2000)) {
        st.last_label_refresh = Some(Instant::now());
        refresh_match_teams(ctx, st);
        let in_bp = matches!(st.scene, Some(ClientSceneKindV1::Match));
        let mut paths: Vec<String> = fixed_name_paths()
            .into_iter()
            .filter(|p| if in_bp { p.starts_with("main.") } else { p.starts_with("ingame.") })
            .filter(|p| ctx.ui_exists(p))
            .collect();
        if !in_bp {
            paths.extend(dynamic_name_paths(ctx));
        }
        st.label_paths = paths;
        st.perf.refresh_us = st.perf.refresh_us.max(t0.elapsed().as_micros() as u64);
    }
    if st.names.is_empty() {
        return;
    }
    let t1 = Instant::now();
    // Notificações de abate etc.: varredura pequena a cada ~0,25 s.
    if matches!(st.scene, Some(ClientSceneKindV1::InGame))
        && st.last_dynamic_scan.map_or(true, |t| t.elapsed() > Duration::from_millis(250))
    {
        st.last_dynamic_scan = Some(Instant::now());
        let mut out = vec![];
        let mut budget = DYNAMIC_NODE_CAP;
        for root in DYNAMIC_ROOTS {
            collect_labels_small(ctx, root, 0, &mut budget, &mut out);
        }
        st.dynamic_paths = out;
    }
    let mut paths = std::mem::take(&mut st.label_paths);
    let n_fixed = paths.len();
    paths.extend(std::mem::take(&mut st.dynamic_paths));
    for p in &paths {
        let Some(text) = ctx.ui_text(p) else { continue };
        if text.is_empty() {
            continue;
        }
        if let Some(n) = tagged_text(st, &text) {
            if n != text && ctx.ui_set_text(p, &n) {
                st.perf.sets += 1;
            }
        }
    }
    if matches!(st.scene, Some(ClientSceneKindV1::InGame)) {
        rewrite_kill_message(ctx, st);
    }
    st.perf.ticks += 1;
    st.perf.tick_us_total += t1.elapsed().as_micros() as u64;
    st.perf.labels = paths.len();
    st.dynamic_paths = paths.split_off(n_fixed);
    st.label_paths = paths;

    // Uma linha de desempenho a cada ~10 s no mod.log.
    if st.perf.since.map_or(true, |t| t.elapsed() > Duration::from_secs(10)) {
        if st.perf.ticks > 0 {
            log_line(&format!(
                "perf: {} labels, tick médio {} us, maior refresh {} us, {} set_text em {} ticks",
                st.perf.labels,
                st.perf.tick_us_total / st.perf.ticks,
                st.perf.refresh_us,
                st.perf.sets,
                st.perf.ticks
            ));
        }
        st.perf = Perf { since: Some(Instant::now()), ..Perf::default() };
    }
}

const KILL_LABEL: &str = "ingame.center_log.message.text";

/// Nome (já com tag) do jogador do time `team` (0 = azul, 1 = vermelho) na rota `lane`.
fn lane_player(ctx: &mut StableClient<'_>, st: &mut ClientState, team: usize, lane: u32) -> Option<String> {
    let side = if team == 0 { "blue" } else { "red" };
    let lane = LANES.get(lane as usize)?;
    let raw = ctx.ui_text(&format!("ingame.player_detail.data.{}.{}_player.name", lane, side))?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(tagged_text(st, &raw).unwrap_or(raw))
}

/// Diagnóstico: registra cada mudança de estado da mensagem central (existe,
/// visível, texto = chave do jogo / texto nosso), com o relógio, para entender
/// como o jogo enfileira mensagens seguidas. No máximo 600 linhas por partida.
fn log_message_state(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    let exists = ctx.ui_exists("ingame.center_log.message");
    let visible = ctx.ui_visible("ingame.center_log.message");
    let raw = ctx.ui_text(KILL_LABEL);
    let class = match raw.as_deref() {
        None => "sem texto".to_string(),
        Some(t) if t.starts_with('#') => format!("CHAVE {}", t.rsplit('?').next().unwrap_or(t)),
        Some(t) if st.kill_last_set.as_deref() == Some(t) => "nosso".to_string(),
        Some(t) => format!("outro {:?}", t),
    };
    let state = format!("existe={} visível={:?} {}", exists, visible, class);
    if st.msg_state.as_deref() != Some(state.as_str()) && st.msg_log_lines < 600 {
        st.msg_log_lines += 1;
        let clock = ctx.ui_text("ingame.header.game_time.value").unwrap_or_default();
        log_line(&format!("msg [{}] {}", clock, state));
        st.msg_state = Some(state);
    }
}

fn rewrite_kill_message(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    log_message_state(ctx, st);
    let Some(key) = ctx.ui_text(KILL_LABEL) else { return };
    if !key.starts_with('#') {
        return; // já é texto nosso (ou vazio)
    }
    if key.contains("match.log.blue_") || key.contains("match.log.red_") {
        rewrite_team_message(ctx, st, &key);
        return;
    }
    let template = match st.kill_templates.get(&key) {
        Some(t) => t.clone(),
        None => {
            let t = ctx
                .i18n(&key)
                .or_else(|| ctx.i18n(key.trim_start_matches('#')))
                .filter(|t| t.contains("{Killer}") || t.contains("{Killed}"));
            st.kill_templates.insert(key.clone(), t.clone());
            t
        }
    };
    let Some(template) = template else { return };
    let Some((k, total, secs)) = kill_for_screen(ctx) else { return };
    let killer = lane_player(ctx, st, k.killer_team, k.killer_lane);
    let killed = lane_player(ctx, st, 1 - k.killer_team.min(1), k.killed_lane);
    let (Some(killer), Some(killed)) = (killer, killed) else { return };
    let text = template.replace("{Killer}", &killer).replace("{Killed}", &killed);
    let ok = ctx.ui_set_text(KILL_LABEL, &text);
    st.kill_last_set = Some(text.clone());
    if st.kill_logged_tick != Some(k.tick) {
        st.kill_logged_tick = Some(k.tick);
        let sim_tick = *lock_or_inner(&SIM_TICK);
        log_line(&format!(
            "kill: relógio {:?}s, abate no tick {} ({}s), simulação no tick {} ({}s) com {} abates | time {} rota {} -> rota {} | {:?} | set_text={}",
            secs, k.tick, k.tick / 60, sim_tick, sim_tick / 60, total, k.killer_team, k.killer_lane, k.killed_lane, text, ok
        ));
    }
}

/// "<#adb9ffff>Blue Team<> has slain Serpen!" -> "<#adb9ffff>Ei Nerd Esports<> has slain Serpen!".
/// Troca só o texto dentro do primeiro trecho colorido (o "Blue/Red Team" no idioma do
/// jogo) pelo nome COMPLETO do time (pedido do autor; nas kills de jogador é a tag).
fn rewrite_team_message(ctx: &mut StableClient<'_>, st: &mut ClientState, key: &str) {
    let blue = key.contains("match.log.blue_");
    let label = if blue { "ingame.header.blue_info.team_name" } else { "ingame.header.red_info.team_name" };
    let Some(team) = ctx.ui_text(label) else { return };
    let team = team.trim().to_string();
    if !st.team_tags.contains_key(&team) {
        return; // não é um time conhecido (texto ainda não carregado)
    }
    let template = match st.kill_templates.get(key) {
        Some(t) => t.clone(),
        None => {
            let t = ctx.i18n(key).or_else(|| ctx.i18n(key.trim_start_matches('#')));
            st.kill_templates.insert(key.to_string(), t.clone());
            t
        }
    };
    let Some(template) = template else { return };
    let Some(text) = replace_first_colored(&template, &team) else { return };
    ctx.ui_set_text(KILL_LABEL, &text);
    st.kill_last_set = Some(text);
}

#[derive(Default)]
struct Perf {
    since: Option<Instant>,
    ticks: u64,
    tick_us_total: u64,
    refresh_us: u64,
    sets: u64,
    labels: usize,
}

fn scan_teams(ctx: &mut StableClient<'_>) {
    let mut rows = vec![];
    for tid in ctx.team_ids() {
        if let Some(name) = ctx.team_name(tid) {
            rows.push(vec![tid.to_string(), name.to_string()]);
        }
    }
    if !rows.is_empty() {
        let _ = write_tsv(&data_dir().join("scan_teams.tsv"), "id\tnome_do_time  (gerado pelo mod)", &rows);
    }
    scan_competition_names(ctx);
}

/// Nome que a tela mostra para cada liga/torneio ORIGINAL (o `full_name` é uma chave
/// i18n, e só o cliente traduz). O editor mostra isso em vez do nome interno (TACK).
fn scan_competition_names(ctx: &mut StableClient<'_>) {
    let mut rows = vec![];
    for (label, kind) in [("League", RecordKindV1::League), ("Tournament", RecordKindV1::Tournament)] {
        for id in ctx.record_ids(kind) {
            let internal = ctx
                .save_get_string(&format!("{}{}_{}", KEY_ORIG_COMP, label, id))
                .or_else(|| ctx.record_get_string(kind, id, "name"));
            let Some(internal) = internal else { continue };
            let full = ctx
                .save_get_string(&format!("{}{}_{}", KEY_ORIG_FULL, label, id))
                .or_else(|| ctx.record_get_string(kind, id, "full_name"))
                .unwrap_or_default();
            let shown = if full.starts_with('#') {
                ctx.i18n(&full).or_else(|| ctx.i18n(full.trim_start_matches('#'))).unwrap_or_default()
            } else {
                full
            };
            let shown = shown.trim();
            if !shown.is_empty() && !shown.starts_with('#') {
                rows.push(vec![label.to_string(), id.to_string(), internal, shown.to_string()]);
            }
        }
    }
    if !rows.is_empty() {
        let _ = write_tsv(
            &data_dir().join("scan_competition_names.tsv"),
            "tipo\tid\tnome_interno\tnome_na_tela  (gerado pelo mod)",
            &rows,
        );
    }
}

// ================================================================ sonda (F9)

fn probe_dump(ctx: &mut StableClient<'_>) {
    use std::fmt::Write as _;
    let mut s = String::new();
    let _ = writeln!(s, "==== PROBE {:?}", SystemTime::now());
    let _ = writeln!(s, "scene_kind = {:?}", ctx.scene_kind());
    let _ = writeln!(s, "client_scene_kind = {:?}", ctx.client_scene_kind());
    let _ = writeln!(s, "client_main_tab = {:?}", ctx.client_main_tab());
    let _ = writeln!(s, "player_team_id = {:?}", ctx.player_team_id());

    let teams = ctx.team_ids();
    let aths = ctx.athlete_ids();
    let _ = writeln!(s, "times = {}, atletas = {}", teams.len(), aths.len());
    if let Some(&t) = teams.first() {
        let _ = writeln!(s, "\n--- Team #{} (doc inteiro)\n{:?}", t, ctx.record_get_json(RecordKindV1::Team, t, ""));
    }
    if let Some(&a) = aths.first() {
        let _ = writeln!(s, "\n--- Athlete #{} (doc inteiro)\n{:?}", a, ctx.record_get_json(RecordKindV1::Athlete, a, ""));
    }
    for (label, kind) in [("League", RecordKindV1::League), ("Tournament", RecordKindV1::Tournament)] {
        for id in ctx.record_ids(kind) {
            let _ = writeln!(s, "{} #{} name = {:?}", label, id, ctx.record_get_string(kind, id, "name"));
        }
    }
    for (label, kind) in [
        ("League", RecordKindV1::League),
        ("Tournament", RecordKindV1::Tournament),
        ("LeagueCompetition", RecordKindV1::LeagueCompetition),
        ("TournamentCompetition", RecordKindV1::TournamentCompetition),
    ] {
        let ids = ctx.record_ids(kind);
        let _ = writeln!(s, "\n--- {} ids = {:?}", label, ids);
        for &id in ids.iter().take(3) {
            let doc = ctx.record_get_json(kind, id, "").unwrap_or_default();
            let cut: String = doc.chars().take(6000).collect();
            let _ = writeln!(s, "{} #{} (doc, até 6000 chars)\n{}", label, id, cut);
        }
    }

    for (label, kind) in [
        ("Match", RecordKindV1::Match),
        ("MatchNormal", RecordKindV1::MatchNormal),
        ("MatchPractice", RecordKindV1::MatchPractice),
        ("MatchReplay", RecordKindV1::MatchReplay),
    ] {
        let ids = ctx.record_ids(kind);
        let _ = writeln!(s, "\n--- {} ({} registros), último:", label, ids.len());
        if let Some(&id) = ids.iter().max() {
            let doc = ctx.record_get_json(kind, id, "").unwrap_or_default();
            let cut: String = doc.chars().take(8000).collect();
            let _ = writeln!(s, "{} #{}\n{}", label, id, cut);
        }
    }
    {
        let kills = lock_or_inner(&KILLS).clone();
        let _ = writeln!(s, "\nSIM_TICK = {} | KILLS ({}):", *lock_or_inner(&SIM_TICK), kills.len());
        for k in kills {
            let _ = writeln!(s, "  {:?}", k);
        }
    }

    let _ = writeln!(s, "\n--- Árvore de UI (path | runner | texto)");
    dump_ui(ctx, "", 0, &mut s);

    let path = data_dir().join("probe.txt");
    let _ = std::fs::create_dir_all(data_dir());
    let _ = std::fs::write(&path, s);
    log_line(&format!("probe gravado em {:?}", path));
}

fn dump_ui(ctx: &mut StableClient<'_>, path: &str, depth: usize, s: &mut String) {
    use std::fmt::Write as _;
    if depth > 24 || s.len() > 4_000_000 {
        return;
    }
    for child in ctx.ui_child_names(path) {
        let p = if path.is_empty() { child.clone() } else { format!("{}.{}", path, child) };
        let runner = ctx.ui_runner_name(&p).unwrap_or_default();
        let text = ctx.ui_text(&p).unwrap_or_default();
        let vis = ctx.ui_visible(&p);
        let _ = writeln!(s, "{}{} | {} | {:?} | visible={:?}", "  ".repeat(depth), p, runner, text, vis);
        // Chave i18n: mostra também o texto traduzido e o estado do nó (para achar
        // onde ficam os argumentos, ex.: nomes na mensagem de kill).
        if text.starts_with('#') && !p.contains(".champions.") {
            let _ = writeln!(s, "{}    i18n => {:?}", "  ".repeat(depth), ctx.i18n(&text).or_else(|| ctx.i18n(text.trim_start_matches('#'))));
            if p.starts_with("ingame.center_log") || p.starts_with("ingame.kills") {
                let _ = writeln!(s, "{}    state => {:?}", "  ".repeat(depth), ctx.ui_state_json(&p));
            }
        }
        dump_ui(ctx, &p, depth + 1, s);
    }
}

// ================================================================ servidor

#[derive(Default)]
struct ServerState {
    /// (competitions.tsv, config.ini): reaplica quando qualquer um muda.
    comp_stamp: (Option<SystemTime>, Option<SystemTime>),
    comp_applied_once: bool,
}

#[derive(Default)]
struct Server {
    st: Mutex<ServerState>,
}

const KEY_ORIG_COMP: &str = "orig_comp_"; // + "League_12" -> nome original
/// + "League_12" -> `full_name` original. É o campo que a tela mostra (chave i18n
/// tipo "#asset/base/text/ui?tournament.masters"); `name` é só interno. Visto no F9.
const KEY_ORIG_FULL: &str = "orig_full_";
const KEY_ORIG_ATH: &str = "orig_ath_"; // + id do atleta -> nome original (modo record)

impl StableServerExtension for Server {
    fn on_server_start(&self, ctx: &mut StableServerCtx<'_>) {
        log_line("server start");
        // Se o jogo fechou no meio de uma partida no modo record, devolve os nomes.
        restore_athletes(ctx);
        let mut st = self.lock();
        apply_competitions(ctx, &mut st, true);
    }

    fn after_management_tick(&self, ctx: &mut StableServerCtx<'_>) {
        let mut st = self.lock();
        apply_competitions(ctx, &mut st, false);
    }

    fn handle_command(&self, ctx: &mut StableServerCtx<'_>, cmd: &StableCommand<'_>) -> CommandResultV1 {
        match cmd.command {
            "tags_on" => {
                // Payload = ids dos times (um por linha). Vazio = todos (modo record antigo).
                let only: Vec<usize> = String::from_utf8_lossy(cmd.payload)
                    .lines()
                    .filter_map(|l| l.trim().parse().ok())
                    .collect();
                tag_athletes(ctx, &only);
                CommandResultV1::Handled
            }
            "tags_off" => {
                restore_athletes(ctx);
                let teams: Vec<String> = String::from_utf8_lossy(cmd.payload)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if !teams.is_empty() {
                    contamination_check(ctx, &teams);
                }
                CommandResultV1::Handled
            }
            _ => CommandResultV1::Pass,
        }
    }
}

impl Server {
    fn lock(&self) -> std::sync::MutexGuard<'_, ServerState> {
        match self.st.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        }
    }
}

/// Guarda o nome original de cada liga/torneio no save (uma vez), grava o scan
/// para o editor e aplica os nomes novos. Só reaplica quando competitions.tsv muda.
fn apply_competitions(ctx: &mut StableServerCtx<'_>, st: &mut ServerState, force: bool) {
    let file = data_dir().join("competitions.tsv");
    let stamp = (file_stamp(&file), file_stamp(&data_dir().join("config.ini")));
    if !force && st.comp_applied_once && stamp == st.comp_stamp {
        return;
    }
    st.comp_stamp = stamp;
    st.comp_applied_once = true;

    // Ligas desligadas = mapa vazio: todo campeonato volta ao nome original.
    let leagues_on = load_config().leagues;
    let map = if leagues_on { competition_map(&read_tsv(&file)) } else { HashMap::new() };
    let mut scan = vec![];
    let mut changed = 0;
    let mut full_failed = 0;
    for (label, kind) in [("League", RecordKindV1::League), ("Tournament", RecordKindV1::Tournament)] {
        for id in ctx.record_ids(kind) {
            let key = format!("{}{}_{}", KEY_ORIG_COMP, label, id);
            let original = match ctx.save_get_string(&key) {
                Some(o) => o.to_string(),
                None => {
                    let Some(cur) = ctx.record_get_string(kind, id, "name") else { continue };
                    let cur = cur.to_string();
                    ctx.save_set_string(&key, &cur);
                    cur
                }
            };
            scan.push(vec![label.to_string(), id.to_string(), original.clone()]);
            let target = renamed_competition(&original, &map).unwrap_or_else(|| original.clone());
            let current = ctx.record_get_string(kind, id, "name").map(|s| s.to_string()).unwrap_or_default();
            if current != target && ctx.record_set_string(kind, id, "name", &target) {
                changed += 1;
            }

            // full_name: o que aparece no calendário/abas. Sem rename, volta ao original.
            let fkey = format!("{}{}_{}", KEY_ORIG_FULL, label, id);
            let orig_full = match ctx.save_get_string(&fkey) {
                Some(o) => Some(o),
                None => {
                    let cur = ctx.record_get_string(kind, id, "full_name");
                    if let Some(ref c) = cur {
                        ctx.save_set_string(&fkey, c);
                    }
                    cur
                }
            };
            if let Some(orig_full) = orig_full {
                let full_target = if target != original { target.clone() } else { orig_full };
                let full_cur = ctx.record_get_string(kind, id, "full_name").unwrap_or_default();
                if full_cur != full_target && !ctx.record_set_string(kind, id, "full_name", &full_target) {
                    full_failed += 1;
                }
            }
        }
    }
    if full_failed > 0 {
        log_line(&format!("AVISO: o jogo recusou mudar full_name em {} campeonatos", full_failed));
    }
    let _ = write_tsv(&data_dir().join("scan_competitions.tsv"), "tipo\tid\tnome_original  (gerado pelo mod)", &scan);
    log_line(&format!(
        "campeonatos ({}): {} encontrados, {} alterados",
        if leagues_on { "nomes reais" } else { "RESTAURANDO originais" },
        scan.len(),
        changed
    ));
}

/// Renomeia os atletas com time para "TAG Nome" (só dos times em `only_teams`; vazio = todos).
fn tag_athletes(ctx: &mut StableServerCtx<'_>, only_teams: &[usize]) {
    let t0 = Instant::now();
    let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
    let mut team_tag = HashMap::new();
    for tid in ctx.record_ids(RecordKindV1::Team) {
        if let Some(n) = ctx.team_get_string(tid, "name") {
            team_tag.insert(tid, tag_for_team(&n, &tags));
        }
    }
    let mut n = 0;
    for aid in ctx.record_ids(RecordKindV1::Athlete) {
        // Mesmo caminho de athlete_team_map_client.
        let tid = ["contract.InContract.team_id", "team_id", "contract.team_id"]
            .iter()
            .find_map(|p| ctx.athlete_get_i64(aid, p).filter(|v| *v >= 0));
        let Some(tid) = tid else { continue };
        if !only_teams.is_empty() && !only_teams.contains(&(tid as usize)) {
            continue;
        }
        let Some(tag) = team_tag.get(&(tid as usize)) else { continue };
        let key = format!("{}{}", KEY_ORIG_ATH, aid);
        if ctx.save_contains_key(&key) {
            continue; // já marcado
        }
        let Some(name) = ctx.athlete_get_string(aid, "name") else { continue };
        let name = name.to_string();
        ctx.save_set_string(&key, &name);
        if ctx.athlete_set_string(aid, "name", &tagged_name(tag, &name)) {
            n += 1;
        }
    }
    log_line(&format!("modo record: {} atletas marcados ({} ms)", n, t0.elapsed().as_millis()));
}

/// Depois de restaurar: procura "TAG " (tag dos times da partida seguida de
/// espaço, começando palavra) nos registros que o jogo pode ter gravado com os
/// nomes marcados (times/notícias, últimas partidas e replays). Só registra no log.
fn contamination_check(ctx: &mut StableServerCtx<'_>, teams: &[String]) {
    let t0 = Instant::now();
    let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
    let needles: Vec<String> = teams.iter().map(|t| format!("{} ", tag_for_team(t, &tags))).collect();
    let mut docs: Vec<(String, String)> = vec![];
    for tid in ctx.record_ids(RecordKindV1::Team) {
        if let Some(d) = ctx.team_get_json(tid, "") {
            docs.push((format!("Team #{}", tid), d));
        }
    }
    for (label, kind) in [
        ("MatchNormal", RecordKindV1::MatchNormal),
        ("MatchPractice", RecordKindV1::MatchPractice),
        ("MatchReplay", RecordKindV1::MatchReplay),
    ] {
        let mut ids = ctx.record_ids(kind);
        ids.sort_unstable();
        for id in ids.into_iter().rev().take(5) {
            if let Some(d) = ctx.record_get_json(kind, id, "") {
                docs.push((format!("{} #{}", label, id), d));
            }
        }
    }
    let mut hits = 0;
    for (label, d) in &docs {
        for n in &needles {
            let mut from = 0;
            while let Some(pos) = d[from..].find(n.as_str()) {
                let at = from + pos;
                from = at + n.len();
                let starts_word = d[..at].chars().last().map_or(true, |c| !c.is_alphanumeric());
                if !starts_word {
                    continue;
                }
                hits += 1;
                if hits <= 20 {
                    let a = d[..at].char_indices().rev().nth(60).map_or(0, |(i, _)| i);
                    let b = d[at..].char_indices().nth(80).map_or(d.len(), |(i, _)| at + i);
                    log_line(&format!("SUJEIRA? {} ...{}...", label, &d[a..b]));
                }
            }
        }
    }
    log_line(&format!(
        "checagem de sujeira: {} ocorrências de {:?} em {} registros ({} ms)",
        hits,
        needles,
        docs.len(),
        t0.elapsed().as_millis()
    ));
}

fn restore_athletes(ctx: &mut StableServerCtx<'_>) {
    let t0 = Instant::now();
    let keys: Vec<String> = ctx.save_keys().into_iter().filter(|k| k.starts_with(KEY_ORIG_ATH)).collect();
    let mut n = 0;
    for k in keys {
        let Ok(aid) = k[KEY_ORIG_ATH.len()..].parse::<usize>() else { continue };
        if let Some(orig) = ctx.save_get_string(&k) {
            let orig = orig.to_string();
            if ctx.athlete_set_string(aid, "name", &orig) {
                n += 1;
            }
        }
        ctx.save_remove_key(&k);
    }
    if n > 0 {
        log_line(&format!("modo record: {} nomes restaurados ({} ms)", n, t0.elapsed().as_millis()));
    }
}
