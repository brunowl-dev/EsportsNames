//! TFM2 Esports Names
//!
//! 1. Escaneia a database do save (times + ligas/torneios) e grava em
//!    %APPDATA%\TFM2EsportsNames\ para o editor (TFM2NamesEditor.exe) ler.
//! 2. Tags de time nos nicks ("CLD Player") SÓ durante a partida.
//! 3. Renomeia campeonatos (KR DIV 1 -> LCK, Masters -> MSI, ...).
//!
//! ATENÇÃO (rascunho): escrito a partir da documentação oficial
//! (docs/stable-api-reference.md), sem o crate `mod-api-stable` em mãos.
//! Linhas marcadas com `// VERIFICAR` dependem de assinatura/caminho de
//! JSON que precisa ser confirmado com o SDK real e com o dump do F9.

mod core;

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use mod_api_stable::{
    declare_stable_mod, ClientSceneKindV1, CommandResultV1, RecordKindV1, StableClient, StableCommand,
    StableExtension, StableHost, StableMod, StableServerCtx, StableServerExtension,
};

use crate::core::*;

// ================================================================ registro

fn init(_host: &StableHost) -> StableMod {
    log_line("==== tfm2_esports_names init");
    let mut decl = StableMod::new(MOD_ID);
    decl.set_extension(Client::default()); // VERIFICAR: pode exigir Box::new(...)
    decl.set_server_extension(Server::default());
    decl
}

declare_stable_mod!(init);

// ================================================================ config

#[derive(Clone, Copy, PartialEq, Debug)]
enum TagMode {
    /// Reescreve os textos (labels) da tela da partida. Não toca no save.
    Ui,
    /// Renomeia os atletas no servidor ao entrar na partida e restaura ao sair.
    Record,
    Off,
}

struct Config {
    tag_mode: TagMode,
    probe_key: String,
}

fn load_config() -> Config {
    let ini = std::fs::read_to_string(data_dir().join("config.ini")).map(|t| parse_ini(&t)).unwrap_or_default();
    let tag_mode = match ini.get("tag_mode").map(|s| s.to_lowercase()).as_deref() {
        Some("record") => TagMode::Record,
        Some("off") => TagMode::Off,
        _ => TagMode::Ui,
    };
    let probe_key = ini.get("probe_key").cloned().unwrap_or_else(|| "F9".to_string());
    Config { tag_mode, probe_key }
}

// ================================================================ time do atleta

/// Descobre o time de cada atleta. O caminho exato no JSON do registro ainda
/// não está documentado, então tenta vários candidatos.  // VERIFICAR com dump F9
fn athlete_team_map_client(ctx: &mut StableClient<'_>) -> HashMap<usize, usize> {
    let mut map = HashMap::new();

    // Caminho A: o registro do atleta aponta para o time.
    const ATHLETE_PATHS: &[&str] = &["team", "team_id", "contract.team", "contract.team_id"];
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
    last_scan: Option<Instant>,
    last_tick: Option<Instant>,
    last_label_refresh: Option<Instant>,
    label_paths: Vec<String>,
    /// (nome, tag), nome mais longo primeiro
    names: Vec<(String, String)>,
    /// texto original -> texto com tag, para não reprocessar
    rewritten: HashMap<String, String>,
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
        let now_match = matches!(ctx.client_scene_kind(), Some(ClientSceneKindV1::Match)); // VERIFICAR: BP fica dentro de Match?
        if now_match != st.in_match {
            st.in_match = now_match;
            if now_match {
                log_line("entrou na partida");
                st.names = build_name_tags(ctx);
                st.rewritten.clear();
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

        if now_match && cfg.tag_mode == TagMode::Ui {
            // ~8x por segundo é suficiente e barato.
            if st.last_tick.map_or(true, |t| t.elapsed() > Duration::from_millis(120)) {
                st.last_tick = Some(Instant::now());
                rewrite_labels(ctx, &mut st);
            }
        }
    }
}

// Config relida no máximo a cada 2 s (o editor pode mudar enquanto o jogo roda).
fn load_config_cached(st: &mut ClientState) -> Config {
    if st.cfg_at.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
        st.cfg_at = Some(Instant::now());
        st.cfg = Some(load_config());
    }
    match st.cfg.as_ref() {
        Some(c) => Config { tag_mode: c.tag_mode, probe_key: c.probe_key.clone() },
        None => load_config(),
    }
}

fn build_name_tags(ctx: &mut StableClient<'_>) -> Vec<(String, String)> {
    let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
    let team_of = athlete_team_map_client(ctx);
    let mut team_tag: HashMap<usize, String> = HashMap::new();
    for tid in ctx.team_ids() {
        if let Some(name) = ctx.team_name(tid) {
            team_tag.insert(tid, tag_for_team(&name, &tags));
        }
    }
    let mut v = vec![];
    for aid in ctx.athlete_ids() {
        let (Some(tid), Some(name)) = (team_of.get(&aid), ctx.athlete_name(aid)) else { continue };
        if let Some(tag) = team_tag.get(tid) {
            v.push((name.to_string(), tag.clone()));
        }
    }
    log_line(&format!("tags montadas: {} atletas com time ({} atletas no total)", v.len(), ctx.athlete_ids().len()));
    sort_longest_first(v)
}

fn collect_labels(ctx: &mut StableClient<'_>, path: &str, depth: usize, out: &mut Vec<String>) {
    if depth > 24 || out.len() > 4000 {
        return;
    }
    for child in ctx.ui_child_names(path) {
        let p = if path.is_empty() { child.clone() } else { format!("{}.{}", path, child) };
        if ctx.ui_runner_name(&p).as_deref() == Some("label") {
            out.push(p.clone());
        }
        collect_labels(ctx, &p, depth + 1, out);
    }
}

fn rewrite_labels(ctx: &mut StableClient<'_>, st: &mut ClientState) {
    if st.names.is_empty() {
        return;
    }
    // A UI da partida cria/remove nós (placar, kill feed): reindexa a cada 1,5 s.
    if st.last_label_refresh.map_or(true, |t| t.elapsed() > Duration::from_millis(1500)) {
        st.last_label_refresh = Some(Instant::now());
        let mut v = vec![];
        collect_labels(ctx, "", 0, &mut v);
        st.label_paths = v;
    }
    let paths = st.label_paths.clone();
    for p in paths {
        let Some(text) = ctx.ui_text(&p) else { continue };
        if text.is_empty() {
            continue;
        }
        let new = match st.rewritten.get(&text) {
            Some(n) => Some(n.clone()),
            None => {
                let n = apply_tags(&text, &st.names);
                if let Some(ref n) = n {
                    st.rewritten.insert(text.clone(), n.clone());
                }
                n
            }
        };
        if let Some(n) = new {
            if n != text {
                ctx.ui_set_text(&p, &n);
            }
        }
    }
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
        dump_ui(ctx, &p, depth + 1, s);
    }
}

// ================================================================ servidor

#[derive(Default)]
struct ServerState {
    comp_stamp: Option<SystemTime>,
    comp_applied_once: bool,
}

#[derive(Default)]
struct Server {
    st: Mutex<ServerState>,
}

const KEY_ORIG_COMP: &str = "orig_comp_"; // + "League_12" -> nome original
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
                tag_athletes(ctx);
                CommandResultV1::Handled
            }
            "tags_off" => {
                restore_athletes(ctx);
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
    let stamp = file_stamp(&file);
    if !force && st.comp_applied_once && stamp == st.comp_stamp {
        return;
    }
    st.comp_stamp = stamp;
    st.comp_applied_once = true;

    let map = competition_map(&read_tsv(&file));
    let mut scan = vec![];
    let mut changed = 0;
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
        }
    }
    let _ = write_tsv(&data_dir().join("scan_competitions.tsv"), "tipo\tid\tnome_original  (gerado pelo mod)", &scan);
    log_line(&format!("campeonatos: {} encontrados, {} renomeados", scan.len(), changed));
}

/// Modo record: renomeia TODOS os atletas com time para "TAG Nome".
fn tag_athletes(ctx: &mut StableServerCtx<'_>) {
    let tags = parse_tags(&read_tsv(&data_dir().join("tags.tsv")));
    let mut team_tag = HashMap::new();
    for tid in ctx.record_ids(RecordKindV1::Team) {
        if let Some(n) = ctx.team_get_string(tid, "name") {
            team_tag.insert(tid, tag_for_team(&n, &tags));
        }
    }
    let mut n = 0;
    for aid in ctx.record_ids(RecordKindV1::Athlete) {
        // VERIFICAR caminho do time no atleta (ver athlete_team_map_client).
        let tid = ["team", "team_id", "contract.team", "contract.team_id"]
            .iter()
            .find_map(|p| ctx.athlete_get_i64(aid, p).filter(|v| *v >= 0));
        let Some(tid) = tid else { continue };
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
    log_line(&format!("modo record: {} atletas marcados", n));
}

fn restore_athletes(ctx: &mut StableServerCtx<'_>) {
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
        log_line(&format!("modo record: {} nomes restaurados", n));
    }
}
