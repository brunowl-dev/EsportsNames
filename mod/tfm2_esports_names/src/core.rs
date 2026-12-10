//! Lógica pura (sem dependência do SDK do jogo) — testável com `cargo test`.
//!
//! Formatos de arquivo compartilhados com o editor (TFM2NamesEditor.exe),
//! todos UTF-8, uma entrada por linha, campos separados por TAB:
//!
//!   scan_teams.tsv         id \t nome_do_time                       (escrito pelo mod)
//!   scan_competitions.tsv  tipo \t id \t nome_original             (escrito pelo mod)
//!   tags.tsv               nome_do_time \t TAG                      (escrito pelo editor)
//!   competitions.tsv       nome_original \t nome_novo              (escrito pelo editor)
//!   config.ini             chave=valor                              (editor ou à mão)
//!
//! Linhas vazias e linhas começando com '#' são ignoradas.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MOD_ID: &str = "tfm2_esports_names";
pub const DATA_DIR_NAME: &str = "TFM2EsportsNames";

/// Pasta compartilhada entre o mod e o editor: %APPDATA%\TFM2EsportsNames
/// (fallback: ./config/tfm2_esports_names, relativo à pasta do jogo).
pub fn data_dir() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(app) => Path::new(&app).join(DATA_DIR_NAME),
        None => PathBuf::from("config").join(MOD_ID),
    }
}

// ---------------------------------------------------------------- TSV

pub fn parse_tsv(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').map(|s| s.to_string()).collect())
        .collect()
}

pub fn read_tsv(path: &Path) -> Vec<Vec<String>> {
    fs::read_to_string(path).map(|t| parse_tsv(t.trim_start_matches('\u{feff}'))).unwrap_or_default()
}

/// Tira TAB e quebras de linha de um campo antes de gravar.
pub fn clean_field(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

/// Grava de forma atômica (arquivo temporário + rename) para o editor
/// nunca ler um arquivo pela metade.
pub fn write_tsv(path: &Path, header: &str, rows: &[Vec<String>]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        writeln!(f, "# {}", header)?;
        for row in rows {
            let line: Vec<String> = row.iter().map(|c| clean_field(c)).collect();
            writeln!(f, "{}", line.join("\t"))?;
        }
    }
    fs::rename(&tmp, path)
}

pub fn file_stamp(path: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

pub fn parse_ini(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
        .collect()
}

// ---------------------------------------------------------------- tags

/// Tamanho máximo da tag (a Riot hoje aceita 4: "NERD"; antes eram 3).
pub const MAX_TAG: usize = 4;

/// Tag padrão: as 4 primeiras letras/dígitos do nome do time, em maiúsculas.
/// "CLAUDE" -> "CLAU", "paiN Gaming" -> "PAIN", "Ei Nerd Esports" -> "EINE".
pub fn default_tag(team_name: &str) -> String {
    team_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(MAX_TAG)
        .flat_map(|c| c.to_uppercase())
        .collect()
}

/// Tag válida: 1 a MAX_TAG caracteres, sem espaço/TAB.
pub fn sanitize_tag(tag: &str) -> Option<String> {
    let t: String = tag.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let n = t.chars().count();
    if (1..=MAX_TAG).contains(&n) { Some(t) } else { None }
}

/// tags.tsv -> mapa nome_do_time -> TAG
pub fn parse_tags(rows: &[Vec<String>]) -> HashMap<String, String> {
    rows.iter()
        .filter(|r| r.len() >= 2)
        .filter_map(|r| sanitize_tag(&r[1]).map(|t| (r[0].trim().to_string(), t)))
        .collect()
}

pub fn tag_for_team(team_name: &str, tags: &HashMap<String, String>) -> String {
    tags.get(team_name.trim()).cloned().unwrap_or_else(|| default_tag(team_name))
}

pub fn tagged_name(tag: &str, name: &str) -> String {
    if tag.is_empty() { name.to_string() } else { format!("{} {}", tag, name) }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Aplica todas as tags num texto. Nomes mais longos primeiro, para
/// "Faker Jr" não ser atingido por "Faker".
pub fn apply_tags(text: &str, names_longest_first: &[(String, String)]) -> Option<String> {
    // Varredura única: em cada posição tenta o nome mais longo primeiro e pula
    // o trecho casado, para um nome nunca ser marcado dentro de outro.
    let mut out = String::with_capacity(text.len() + 16);
    let mut changed = false;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let left_ok = text[..i].chars().last().map_or(true, |c| !is_word_char(c));
        let mut matched = false;
        if left_ok {
            for (name, tag) in names_longest_first {
                if name.is_empty() || tag.is_empty() || !rest.starts_with(name.as_str()) {
                    continue;
                }
                let right_ok = rest[name.len()..].chars().next().map_or(true, |c| !is_word_char(c));
                if !right_ok {
                    continue;
                }
                let prefix = format!("{} ", tag);
                if !out.ends_with(&prefix) {
                    out.push_str(&prefix);
                    changed = true;
                }
                out.push_str(name);
                i += name.len();
                matched = true;
                break;
            }
        }
        if !matched {
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    if changed { Some(out) } else { None }
}

pub fn sort_longest_first(mut v: Vec<(String, String)>) -> Vec<(String, String)> {
    v.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()).then(a.0.cmp(&b.0)));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

/// Troca o texto do primeiro trecho colorido "<#rrggbbaa>...<>" por `new`.
/// Usado nas mensagens do jogo "<#adb9ffff>Blue Team<> has slain Serpen!".
pub fn replace_first_colored(text: &str, new: &str) -> Option<String> {
    let start = text.find("<#")?;
    let open_end = start + text[start..].find('>')? + 1;
    let close = open_end + text[open_end..].find("<>")?;
    Some(format!("{}{}{}", &text[..open_end], new, &text[close..]))
}

// ---------------------------------------------------------------- campeonatos

/// "KR DIV 1" / "Kr Div. 1" / "#asset/base/text/league?kr_div_1" -> "krdiv1"
pub fn norm_key(name: &str) -> String {
    // Se for chave i18n ("#asset/...?a.b.kr_div_1.name"), usa o trecho mais informativo.
    let core = if name.starts_with('#') {
        let q = name.rsplit('?').next().unwrap_or(name);
        q.split('.').filter(|p| *p != "name" && *p != "title").last().unwrap_or(q)
    } else {
        name
    };
    core.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Mapeamento pedido pelo usuário (vale quando competitions.tsv não diz nada).
pub const DEFAULT_COMPETITIONS: &[(&str, &str)] = &[
    ("Masters", "Mid-Season Invitational"),
    ("Champions", "Worlds"),
    ("KR DIV 1", "LCK"),
    ("KR DIV 2", "LCK Academy"),
    ("CN DIV 1", "LPL"),
    ("CN DIV 2", "LPL Academy"),
    ("EU DIV 1", "LEC"),
    ("EU DIV 2", "LEC Academy"),
    ("NA DIV 1", "LCS"),
    ("NA DIV 2", "LCS Academy"),
    ("SA DIV 1", "CBLOL"),
    ("SA DIV 2", "Circuitão"),
    ("JP DIV 1", "LCP"),
    ("JP DIV 2", "LCP Academy"),
    // Nomes internos que o jogo 0.8.0 guarda no registro da liga (vistos no F9):
    // TAC + região (K=Coreia, C=China, E=Europa, A=América do Norte, S=América do Sul,
    // J=Japão) + "2" na segunda divisão.
    ("TACK", "LCK"),
    ("TACK2", "LCK Academy"),
    ("TACC", "LPL"),
    ("TACC2", "LPL Academy"),
    ("TACE", "LEC"),
    ("TACE2", "LEC Academy"),
    ("TACA", "LCS"),
    ("TACA2", "LCS Academy"),
    ("TACS", "CBLOL"),
    ("TACS2", "Circuitão"),
    ("TACJ", "LCP"),
    ("TACJ2", "LCP Academy"),
    // Challengers Eastern / Western ficam como estão.
];

/// Mapa chave_normalizada -> nome novo. O arquivo do editor vence os padrões;
/// linha com nome novo vazio = manter o original.
pub fn competition_map(file_rows: &[Vec<String>]) -> HashMap<String, String> {
    let mut m: HashMap<String, String> =
        DEFAULT_COMPETITIONS.iter().map(|(k, v)| (norm_key(k), v.to_string())).collect();
    for r in file_rows {
        if r.is_empty() { continue; }
        let key = norm_key(&r[0]);
        let new = r.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
        if new.is_empty() { m.remove(&key); } else { m.insert(key, new); }
    }
    m
}

pub fn renamed_competition(original: &str, map: &HashMap<String, String>) -> Option<String> {
    map.get(&norm_key(original)).filter(|n| n.as_str() != original).cloned()
}

// ---------------------------------------------------------------- log

pub fn log_line(msg: &str) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("mod.log")) {
        let _ = writeln!(f, "{}", msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_tags() {
        assert_eq!(default_tag("CLAUDE"), "CLAU");
        assert_eq!(default_tag("paiN Gaming"), "PAIN");
        assert_eq!(default_tag("Ei Nerd Esports"), "EINE");
        assert_eq!(default_tag("T1"), "T1");
        assert_eq!(default_tag("G2"), "G2");
    }

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_tag(" CLD "), Some("CLD".into()));
        assert_eq!(sanitize_tag("T1"), Some("T1".into()));
        assert_eq!(sanitize_tag("NERD"), Some("NERD".into()));
        assert_eq!(sanitize_tag("ABCDE"), None);
        assert_eq!(sanitize_tag(""), None);
    }

    #[test]
    fn insert_basic() {
        let n = vec![("Sinatra".to_string(), "EIN".to_string())];
        assert_eq!(apply_tags("Lv.10 Sinatra (F1)", &n).unwrap(), "Lv.10 EIN Sinatra (F1)");
        assert_eq!(apply_tags("Sinatra", &n).unwrap(), "EIN Sinatra");
    }

    #[test]
    fn real_ui_texts() {
        // Textos reais vistos no F9 (BP e partida), incluindo nome com espaço no fim.
        let names = sort_longest_first(vec![
            ("Sinatra".into(), "EIN".into()),
            ("Junhao ".into(), "FLU".into()),
        ]);
        assert_eq!(apply_tags("Lv.2 Sinatra (F1)", &names).as_deref(), Some("Lv.2 EIN Sinatra (F1)"));
        assert_eq!(apply_tags("Lv.2 Junhao  (F9)", &names).as_deref(), Some("Lv.2 FLU Junhao  (F9)"));
        assert_eq!(apply_tags("Junhao ", &names).as_deref(), Some("FLU Junhao "));
        // Já marcado: não marca de novo.
        assert_eq!(apply_tags("Lv.2 EIN Sinatra (F1)", &names), None);
        // Chat da partida, com marcação de cor do jogo.
        let zay = sort_longest_first(vec![("Zay".into(), "EIN".into())]);
        assert_eq!(
            apply_tags("<#5873ffff>Zay:<> Got enough gold, heading back", &zay).as_deref(),
            Some("<#5873ffff>EIN Zay:<> Got enough gold, heading back")
        );
    }

    #[test]
    fn team_messages() {
        assert_eq!(
            replace_first_colored("<#adb9ffff>Blue Team<> has slain Serpen!", "EIN").as_deref(),
            Some("<#adb9ffff>EIN<> has slain Serpen!")
        );
        assert_eq!(
            replace_first_colored("<#adb9ffff>Blue Team<>'s turret has been destroyed!", "EIN").as_deref(),
            Some("<#adb9ffff>EIN<>'s turret has been destroyed!")
        );
        assert_eq!(replace_first_colored("sem cor", "EIN"), None);
    }

    #[test]
    fn insert_no_double_and_word_boundary() {
        let n = vec![("Sinatra".to_string(), "EIN".to_string())];
        assert_eq!(apply_tags("EIN Sinatra", &n), None);
        assert_eq!(apply_tags("Sinatras", &n), None);
        assert_eq!(apply_tags("Robo", &[("Rob".to_string(), "PAI".to_string())]), None);
    }

    #[test]
    fn apply_longest_first() {
        let names = sort_longest_first(vec![
            ("Faker".into(), "T1".into()),
            ("Faker Jr".into(), "GEN".into()),
        ]);
        assert_eq!(apply_tags("Faker Jr", &names).unwrap(), "GEN Faker Jr");
        assert_eq!(apply_tags("Faker x Faker Jr", &names).unwrap(), "T1 Faker x GEN Faker Jr");
        assert_eq!(apply_tags("T1 Faker", &names), None);
        assert_eq!(apply_tags("Lv.9 Robo", &[("Robo".into(), "PAI".into())]).unwrap(), "Lv.9 PAI Robo");
    }

    #[test]
    fn competitions() {
        assert_eq!(norm_key("KR DIV 1"), "krdiv1");
        assert_eq!(norm_key("Kr Div. 1"), "krdiv1");
        assert_eq!(norm_key("#asset/base/text/league?name.kr_div_1"), "krdiv1");
        let m = competition_map(&[]);
        assert_eq!(renamed_competition("KR DIV 1", &m).as_deref(), Some("LCK"));
        assert_eq!(renamed_competition("Challengers Eastern", &m), None);
        assert_eq!(renamed_competition("TACK", &m).as_deref(), Some("LCK"));
        assert_eq!(renamed_competition("TACS2", &m).as_deref(), Some("Circuitão"));
        assert_eq!(renamed_competition("Challengers E", &m), None);
        let m2 = competition_map(&[vec!["KR DIV 1".into(), "LCK 2027".into()], vec!["Masters".into(), "".into()]]);
        assert_eq!(renamed_competition("KR DIV 1", &m2).as_deref(), Some("LCK 2027"));
        assert_eq!(renamed_competition("Masters", &m2), None);
    }

    #[test]
    fn tsv_roundtrip() {
        let p = std::env::temp_dir().join("tfm2_test.tsv");
        write_tsv(&p, "teste", &[vec!["CLAUDE".into(), "CL\tD".into()]]).unwrap();
        let rows = read_tsv(&p);
        assert_eq!(rows, vec![vec!["CLAUDE".to_string(), "CL D".to_string()]]);
    }
}
