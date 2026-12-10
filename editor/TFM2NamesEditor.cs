// TFM2 Esports Names — editor de tags e nomes de campeonatos (pt/en/ko/zh).
// Código escrito pelo Claude Opus (IA).
// Compila com o csc do .NET Framework 4 que já vem no Windows (ver build.bat).
// Mantido em C# 5 (sem $"", sem ?.) para funcionar com esse compilador.
//
// Lê o que o mod escaneou do save e grava os arquivos que o mod aplica:
//   %APPDATA%\TFM2EsportsNames\scan_teams.tsv         (mod -> editor)
//   %APPDATA%\TFM2EsportsNames\scan_competitions.tsv  (mod -> editor)
//   %APPDATA%\TFM2EsportsNames\scan_competition_names.tsv (mod -> editor: nome na tela)
//   %APPDATA%\TFM2EsportsNames\tags.tsv               (editor -> mod)
//   %APPDATA%\TFM2EsportsNames\competitions.tsv       (editor -> mod)
//   %APPDATA%\TFM2EsportsNames\config.ini             (editor -> mod)

using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows.Forms;

namespace TFM2NamesEditor
{
    static class Files
    {
        public static string Dir
        {
            get
            {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "TFM2EsportsNames");
            }
        }

        public static string P(string name) { return Path.Combine(Dir, name); }

        public static List<string[]> ReadTsv(string name)
        {
            var rows = new List<string[]>();
            string path = P(name);
            if (!File.Exists(path)) return rows;
            foreach (var raw in File.ReadAllLines(path, Encoding.UTF8))
            {
                string line = raw.TrimEnd('\r').TrimStart('\uFEFF');
                if (line.Trim().Length == 0 || line.StartsWith("#")) continue;
                rows.Add(line.Split('\t'));
            }
            return rows;
        }

        static string Clean(string s)
        {
            return (s ?? "").Replace('\t', ' ').Replace('\r', ' ').Replace('\n', ' ');
        }

        public static void WriteTsv(string name, string header, IEnumerable<string[]> rows)
        {
            Directory.CreateDirectory(Dir);
            var sb = new StringBuilder();
            sb.Append("# ").Append(header).Append('\n');
            foreach (var r in rows) sb.Append(string.Join("\t", r.Select(x => Clean(x)).ToArray())).Append('\n');
            string path = P(name), tmp = path + ".tmp";
            File.WriteAllText(tmp, sb.ToString(), new UTF8Encoding(false));
            if (File.Exists(path)) File.Delete(path);
            File.Move(tmp, path);
        }

        public static Dictionary<string, string> ReadIni()
        {
            var d = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            string path = P("config.ini");
            if (!File.Exists(path)) return d;
            foreach (var raw in File.ReadAllLines(path, Encoding.UTF8))
            {
                string l = raw.Trim();
                if (l.Length == 0 || l.StartsWith("#") || l.StartsWith(";")) continue;
                int i = l.IndexOf('=');
                if (i > 0) d[l.Substring(0, i).Trim()] = l.Substring(i + 1).Trim();
            }
            return d;
        }
    }

    static class Rules
    {
        // Mesma regra do mod (core.rs: default_tag).
        // Mesmo limite do mod (core.rs: MAX_TAG).
        public const int MaxTag = 4;

        public static string DefaultTag(string team)
        {
            var sb = new StringBuilder();
            foreach (char c in team)
            {
                if (char.IsLetterOrDigit(c)) sb.Append(char.ToUpperInvariant(c));
                if (sb.Length == MaxTag) break;
            }
            return sb.ToString();
        }

        public static bool ValidTag(string t)
        {
            t = (t ?? "").Trim();
            return t.Length >= 1 && t.Length <= MaxTag && !t.Any(c => char.IsWhiteSpace(c));
        }

        // Mesma regra do mod (core.rs: norm_key).
        public static string NormKey(string name)
        {
            string core = name ?? "";
            if (core.StartsWith("#"))
            {
                string q = core.Split('?').Last();
                var parts = q.Split('.').Where(p => p != "name" && p != "title").ToArray();
                core = parts.Length > 0 ? parts.Last() : q;
            }
            return new string(core.Where(c => char.IsLetterOrDigit(c)).Select(c => char.ToLowerInvariant(c)).ToArray());
        }

        public static readonly string[,] DefaultCompetitions = {
            { "Masters", "Mid-Season Invitational" },
            { "Champions", "Worlds" },
            { "KR DIV 1", "LCK" }, { "KR DIV 2", "LCK Academy" },
            { "CN DIV 1", "LPL" }, { "CN DIV 2", "LPL Academy" },
            { "EU DIV 1", "LEC" }, { "EU DIV 2", "LEC Academy" },
            { "NA DIV 1", "LCS" }, { "NA DIV 2", "LCS Academy" },
            { "SA DIV 1", "CBLOL" }, { "SA DIV 2", "Circuitão" },
            { "JP DIV 1", "LCP" }, { "JP DIV 2", "LCP Academy" },
            // Nomes internos do jogo 0.8.0 (iguais ao core.rs).
            { "TACK", "LCK" }, { "TACK2", "LCK Academy" },
            { "TACC", "LPL" }, { "TACC2", "LPL Academy" },
            { "TACE", "LEC" }, { "TACE2", "LEC Academy" },
            { "TACA", "LCS" }, { "TACA2", "LCS Academy" },
            { "TACS", "CBLOL" }, { "TACS2", "Circuitão" },
            { "TACJ", "LCP" }, { "TACJ2", "LCP Academy" },
        };

        public static string DefaultCompetition(string original)
        {
            string k = NormKey(original);
            for (int i = 0; i < DefaultCompetitions.GetLength(0); i++)
                if (NormKey(DefaultCompetitions[i, 0]) == k) return DefaultCompetitions[i, 1];
            return "";
        }
    }

    // Textos da interface em pt / en / ko / zh. Idioma inicial = idioma do Windows
    // (ou o salvo em config.ini como lang=...), trocável no rodapé.
    static class L
    {
        public static readonly string[] Codes = { "pt", "en", "ko", "zh" };
        public static readonly string[] Names = { "Português", "English", "한국어", "中文" };
        public static string Lang = "en";

        static readonly Dictionary<string, string[]> T = new Dictionary<string, string[]>
        {
            //                 pt, en, ko, zh
            { "title", new[] { "TFM2 Esports Names — Tags & Campeonatos", "TFM2 Esports Names — Tags & Leagues", "TFM2 Esports Names — 태그 & 리그", "TFM2 Esports Names — 战队前缀与联赛" } },
            { "tab_tags", new[] { "Tags dos times", "Team tags", "팀 태그", "战队前缀" } },
            { "tab_comp", new[] { "Campeonatos", "Leagues", "대회", "赛事" } },
            { "search", new[] { "Buscar time:", "Search team:", "팀 검색:", "搜索战队：" } },
            { "reset_tags", new[] { "Restaurar tags padrão", "Reset default tags", "기본 태그로 되돌리기", "恢复默认前缀" } },
            { "col_team", new[] { "Time", "Team", "팀", "战队" } },
            { "col_tag", new[] { "TAG (1–4)", "TAG (1–4)", "태그 (1–4)", "前缀 (1–4)" } },
            { "col_preview", new[] { "No BP e na partida fica", "In draft & match", "밴픽·경기 표시", "BP 与比赛中显示" } },
            { "reset_comp", new[] { "Restaurar nomes padrão (LCK, LPL...)", "Reset default names (LCK, LPL...)", "기본 이름으로 되돌리기 (LCK, LPL...)", "恢复默认名称 (LCK, LPL...)" } },
            { "blank_hint", new[] { "Deixe em branco para manter o nome original.", "Leave blank to keep the original name.", "비워 두면 원래 이름을 유지합니다.", "留空则保留原名。" } },
            { "col_kind", new[] { "Tipo", "Type", "종류", "类型" } },
            { "col_orig", new[] { "Nome no jogo", "In-game name", "게임 내 이름", "游戏内名称" } },
            { "col_new", new[] { "Novo nome", "New name", "새 이름", "新名称" } },
            { "save", new[] { "Salvar", "Save", "저장", "保存" } },
            { "reload", new[] { "Recarregar scan", "Reload scan", "스캔 다시 불러오기", "重新读取扫描" } },
            { "open_dir", new[] { "Abrir pasta", "Open folder", "폴더 열기", "打开文件夹" } },
            { "tag_mode", new[] { "Modo das tags:", "Tag mode:", "태그 모드:", "前缀模式：" } },
            { "tags_on", new[] { "Tags nos nicks (BP e partida)", "Team tags on player names (draft & match)", "선수 이름에 팀 태그 (밴픽·경기)", "选手名显示战队前缀（BP 与比赛）" } },
            { "leagues_on", new[] { "Nomes reais das ligas", "Real league names", "실제 리그 이름 사용", "使用真实联赛名称" } },
            { "restore_leagues", new[] { "Restaurar nomes originais", "Restore original names", "원래 이름으로 복원", "恢复原始名称" } },
            { "restore_title", new[] { "Restaurar ligas", "Restore leagues", "리그 복원", "恢复联赛" } },
            { "restore_msg", new[] {
                "Pronto. Os nomes originais das ligas voltam quando você carregar o save (ou quando o tempo avançar no jogo). Depois disso, pode desinstalar o mod com segurança.",
                "Done. The original league names come back when you load your save (or when time advances in game). After that, you can safely uninstall the mod.",
                "완료. 세이브를 불러오거나 게임 내 시간이 흐르면 원래 리그 이름으로 돌아갑니다. 그 후에 모드를 안전하게 제거할 수 있습니다.",
                "完成。读取存档（或游戏内时间推进）后，联赛会恢复原始名称。之后即可安全卸载模组。" } },
            { "language", new[] { "Idioma:", "Language:", "언어:", "语言：" } },
            { "kind_League", new[] { "Liga", "League", "리그", "联赛" } },
            { "kind_Tournament", new[] { "Torneio", "Tournament", "토너먼트", "杯赛" } },
            { "st_empty", new[] {
                "Nada escaneado ainda. Ative o mod, abra o jogo e carregue um save; depois clique em \"{0}\".",
                "Nothing scanned yet. Enable the mod, start the game and load a save, then click \"{0}\".",
                "아직 스캔된 데이터가 없습니다. 모드를 켜고 게임에서 세이브를 불러온 뒤 \"{0}\"을(를) 누르세요.",
                "尚未扫描到数据。请启用模组、进入游戏并读取存档，然后点击“{0}”。" } },
            { "st_found", new[] {
                "{0} times e {1} campeonatos encontrados no seu save.",
                "{0} teams and {1} competitions found in your save.",
                "세이브에서 팀 {0}개, 대회 {1}개를 찾았습니다.",
                "在你的存档中找到 {0} 支战队和 {1} 项赛事。" } },
            { "invalid_preview", new[] { "(tag inválida)", "(invalid tag)", "(잘못된 태그)", "（前缀无效）" } },
            { "st_reset_tags", new[] {
                "Tags voltaram para as 4 primeiras letras. Clique em \"{0}\" para aplicar.",
                "Tags reset to the first 4 letters. Click \"{0}\" to apply.",
                "태그를 팀 이름 앞 4글자로 되돌렸습니다. 적용하려면 \"{0}\"을(를) 누르세요.",
                "前缀已恢复为战队名前 4 个字母。点击“{0}”以应用。" } },
            { "st_reset_comp", new[] {
                "Nomes padrão restaurados. Clique em \"{0}\" para aplicar.",
                "Default names restored. Click \"{0}\" to apply.",
                "기본 이름으로 되돌렸습니다. 적용하려면 \"{0}\"을(를) 누르세요.",
                "已恢复默认名称。点击“{0}”以应用。" } },
            { "bad_tags", new[] {
                "Estas tags precisam ter de 1 a 4 caracteres, sem espaço:",
                "These tags must be 1 to 4 characters, with no spaces:",
                "다음 태그는 공백 없이 1~4자여야 합니다:",
                "以下前缀必须为 1 到 4 个字符，且不含空格：" } },
            { "bad_title", new[] { "Tag inválida", "Invalid tag", "잘못된 태그", "前缀无效" } },
            { "st_saved", new[] {
                "Salvo! Tags valem na próxima partida; campeonatos mudam quando o dia avançar no jogo.",
                "Saved! Tags apply from the next match; competition names change when the in-game day advances.",
                "저장했습니다! 태그는 다음 경기부터, 대회 이름은 게임 내 날짜가 넘어가면 적용됩니다.",
                "已保存！前缀从下一场比赛开始生效；赛事名称会在游戏内日期推进后更新。" } },
            { "save_error", new[] { "Não consegui salvar em {0}", "Could not save to {0}", "{0}에 저장하지 못했습니다", "无法保存到 {0}" } },
            { "error_title", new[] { "Erro", "Error", "오류", "错误" } },
            { "ai_notice", new[] {
                "Código escrito pelo Claude Opus (IA)",
                "Code written by Claude Opus (AI)",
                "코드 작성: Claude Opus (AI)",
                "代码由 Claude Opus (AI) 编写" } },
        };

        public static string S(string key)
        {
            string[] v;
            if (!T.TryGetValue(key, out v)) return key;
            int i = Array.IndexOf(Codes, Lang);
            return v[i < 0 ? 1 : i];
        }

        public static string F(string key, params object[] args) { return string.Format(S(key), args); }

        public static string Detect()
        {
            string two = System.Globalization.CultureInfo.CurrentUICulture.TwoLetterISOLanguageName;
            return Array.IndexOf(Codes, two) >= 0 ? two : "en";
        }
    }

    class MainForm : Form
    {
        readonly DataGridView tagsGrid = new DataGridView();
        readonly DataGridView compGrid = new DataGridView();
        readonly TextBox search = new TextBox();
        readonly CheckBox tagsOn = new CheckBox { AutoSize = true, Margin = new Padding(12, 7, 3, 3) };
        readonly CheckBox leaguesOn = new CheckBox { AutoSize = true, Margin = new Padding(3, 7, 3, 3) };
        readonly Button restoreLeagues = new Button { AutoSize = true };
        readonly ComboBox lang = new ComboBox();
        readonly Label status = new Label();

        readonly TabPage tTags = new TabPage();
        readonly TabPage tComp = new TabPage();
        readonly Label searchLabel = new Label { AutoSize = true, Margin = new Padding(3, 8, 3, 3) };
        readonly Button resetTags = new Button { AutoSize = true };
        readonly Button resetComp = new Button { AutoSize = true };
        readonly Label blankHint = new Label { AutoSize = true, Margin = new Padding(8, 8, 3, 3) };
        readonly Button save = new Button { AutoSize = true };
        readonly Button reload = new Button { AutoSize = true };
        readonly Button openDir = new Button { AutoSize = true };
        readonly Label langLabel = new Label { AutoSize = true, Margin = new Padding(12, 9, 3, 3) };
        readonly Label aiNotice = new Label { AutoSize = true, ForeColor = Color.DimGray, Margin = new Padding(12, 9, 3, 3) };

        // Status atual guardado como função para ser retraduzido ao trocar o idioma.
        Func<string> statusFn = delegate { return ""; };

        public MainForm()
        {
            var ini0 = Files.ReadIni();
            string savedLang;
            L.Lang = ini0.TryGetValue("lang", out savedLang) && Array.IndexOf(L.Codes, savedLang.ToLowerInvariant()) >= 0
                ? savedLang.ToLowerInvariant() : L.Detect();

            Size = new Size(860, 640);
            MinimumSize = new Size(640, 420);
            StartPosition = FormStartPosition.CenterScreen;
            Font = new Font("Segoe UI", 9.5f);

            var tabs = new TabControl { Dock = DockStyle.Fill };
            tabs.TabPages.Add(tTags);
            tabs.TabPages.Add(tComp);

            // ---- aba tags
            var topTags = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 36, Padding = new Padding(4) };
            topTags.Controls.Add(searchLabel);
            search.Width = 220;
            search.TextChanged += delegate { FilterTeams(); };
            topTags.Controls.Add(search);
            resetTags.Click += delegate { ResetTags(); };
            topTags.Controls.Add(resetTags);
            tagsOn.CheckedChanged += delegate { tagsGrid.Enabled = tagsOn.Checked; };
            topTags.Controls.Add(tagsOn);

            SetupGrid(tagsGrid);
            tagsGrid.Columns.Add(Col("team", true, 60));
            tagsGrid.Columns.Add(Col("tag", false, 15));
            tagsGrid.Columns.Add(Col("preview", true, 25));
            tagsGrid.CellValueChanged += TagChanged;
            tTags.Controls.Add(tagsGrid);
            tTags.Controls.Add(topTags);

            // ---- aba campeonatos
            var topComp = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 36, Padding = new Padding(4) };
            resetComp.Click += delegate { ResetCompetitions(); };
            leaguesOn.CheckedChanged += delegate { compGrid.Enabled = leaguesOn.Checked; resetComp.Enabled = leaguesOn.Checked; };
            restoreLeagues.Click += delegate
            {
                leaguesOn.Checked = false;
                if (SaveAll())
                    MessageBox.Show(this, L.S("restore_msg"), L.S("restore_title"), MessageBoxButtons.OK, MessageBoxIcon.Information);
            };
            topComp.Controls.Add(leaguesOn);
            topComp.Controls.Add(resetComp);
            topComp.Controls.Add(restoreLeagues);
            topComp.Controls.Add(blankHint);

            SetupGrid(compGrid);
            compGrid.Columns.Add(Col("kind", true, 15));
            compGrid.Columns.Add(Col("orig", true, 40));
            compGrid.Columns.Add(Col("new", false, 45));
            tComp.Controls.Add(compGrid);
            tComp.Controls.Add(topComp);

            // ---- rodapé
            var bottom = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 40, Padding = new Padding(4), FlowDirection = FlowDirection.LeftToRight };
            save.Font = new Font(Font, FontStyle.Bold);
            save.Click += delegate { SaveAll(); };
            reload.Click += delegate { LoadAll(); };
            openDir.Click += delegate { Directory.CreateDirectory(Files.Dir); System.Diagnostics.Process.Start(Files.Dir); };
            lang.DropDownStyle = ComboBoxStyle.DropDownList;
            lang.Items.AddRange(L.Names);
            lang.Width = 100;
            lang.SelectedIndex = Array.IndexOf(L.Codes, L.Lang);
            lang.SelectedIndexChanged += delegate
            {
                if (lang.SelectedIndex < 0) return;
                L.Lang = L.Codes[lang.SelectedIndex];
                ApplyTexts();
            };
            bottom.Controls.Add(save);
            bottom.Controls.Add(reload);
            bottom.Controls.Add(openDir);
            bottom.Controls.Add(langLabel);
            bottom.Controls.Add(lang);
            bottom.Controls.Add(aiNotice);

            status.Dock = DockStyle.Bottom;
            status.Height = 24;
            status.Padding = new Padding(6, 4, 6, 0);

            Controls.Add(tabs);
            Controls.Add(bottom);
            Controls.Add(status);

            ApplyTexts();
            LoadAll();
        }

        void ApplyTexts()
        {
            Text = L.S("title");
            tTags.Text = L.S("tab_tags");
            tComp.Text = L.S("tab_comp");
            searchLabel.Text = L.S("search");
            resetTags.Text = L.S("reset_tags");
            tagsGrid.Columns["team"].HeaderText = L.S("col_team");
            tagsGrid.Columns["tag"].HeaderText = L.S("col_tag");
            tagsGrid.Columns["preview"].HeaderText = L.S("col_preview");
            resetComp.Text = L.S("reset_comp");
            blankHint.Text = L.S("blank_hint");
            compGrid.Columns["kind"].HeaderText = L.S("col_kind");
            compGrid.Columns["orig"].HeaderText = L.S("col_orig");
            compGrid.Columns["new"].HeaderText = L.S("col_new");
            save.Text = L.S("save");
            reload.Text = L.S("reload");
            openDir.Text = L.S("open_dir");
            tagsOn.Text = L.S("tags_on");
            leaguesOn.Text = L.S("leagues_on");
            restoreLeagues.Text = L.S("restore_leagues");
            langLabel.Text = L.S("language");
            aiNotice.Text = L.S("ai_notice");
            // Tipo (Liga/Torneio): o valor cru fica no Tag da célula.
            foreach (DataGridViewRow row in compGrid.Rows)
                row.Cells["kind"].Value = KindText(Convert.ToString(row.Cells["kind"].Tag));
            foreach (DataGridViewRow row in tagsGrid.Rows)
            {
                string tag = Convert.ToString(row.Cells["tag"].Value).Trim();
                if (!Rules.ValidTag(tag)) row.Cells["preview"].Value = L.S("invalid_preview");
            }
            status.Text = statusFn();
        }

        void SetStatus(Func<string> f)
        {
            statusFn = f;
            status.Text = f();
        }

        static string KindText(string raw)
        {
            return raw == "League" || raw == "Tournament" ? L.S("kind_" + raw) : raw;
        }

        static void SetupGrid(DataGridView g)
        {
            g.Dock = DockStyle.Fill;
            g.AllowUserToAddRows = false;
            g.AllowUserToDeleteRows = false;
            g.RowHeadersVisible = false;
            g.AutoSizeColumnsMode = DataGridViewAutoSizeColumnsMode.Fill;
            g.SelectionMode = DataGridViewSelectionMode.CellSelect;
            g.EditMode = DataGridViewEditMode.EditOnEnter;
        }

        static DataGridViewTextBoxColumn Col(string name, bool ro, int weight)
        {
            return new DataGridViewTextBoxColumn { Name = name, ReadOnly = ro, FillWeight = weight };
        }

        void LoadAll()
        {
            var savedTags = new Dictionary<string, string>();
            foreach (var r in Files.ReadTsv("tags.tsv"))
                if (r.Length >= 2) savedTags[r[0].Trim()] = r[1].Trim();

            tagsGrid.Rows.Clear();
            var teams = Files.ReadTsv("scan_teams.tsv").Where(r => r.Length >= 2).Select(r => r[1].Trim())
                .Distinct().OrderBy(n => n, StringComparer.CurrentCultureIgnoreCase).ToList();
            foreach (var t in teams)
            {
                string tag;
                if (!savedTags.TryGetValue(t, out tag)) tag = Rules.DefaultTag(t);
                int i = tagsGrid.Rows.Add(t, tag, tag + " Player");
                if (!savedTags.ContainsKey(t)) tagsGrid.Rows[i].Cells["tag"].Style.ForeColor = Color.DimGray;
            }

            var savedComp = new Dictionary<string, string>();
            foreach (var r in Files.ReadTsv("competitions.tsv"))
                if (r.Length >= 1) savedComp[Rules.NormKey(r[0])] = r.Length >= 2 ? r[1].Trim() : "";

            compGrid.Rows.Clear();
            // Nome que a tela mostra (o mod traduz o full_name original); a chave
            // continua sendo o nome interno (TACK), guardado no Tag da célula.
            var shown = new Dictionary<string, string>();
            foreach (var r in Files.ReadTsv("scan_competition_names.tsv").Where(r => r.Length >= 4))
                shown[r[0].Trim() + "_" + r[1].Trim()] = r[3].Trim();
            var seen = new HashSet<string>();
            foreach (var r in Files.ReadTsv("scan_competitions.tsv").Where(r => r.Length >= 3))
            {
                string orig = r[2].Trim();
                if (!seen.Add(Rules.NormKey(orig))) continue;
                string nw;
                if (!savedComp.TryGetValue(Rules.NormKey(orig), out nw)) nw = Rules.DefaultCompetition(orig);
                string display;
                if (!shown.TryGetValue(r[0].Trim() + "_" + r[1].Trim(), out display) || display.Length == 0) display = orig;
                int i = compGrid.Rows.Add(KindText(r[0]), display, nw);
                compGrid.Rows[i].Cells["kind"].Tag = r[0];
                compGrid.Rows[i].Cells["orig"].Tag = orig;
                if (display != orig) compGrid.Rows[i].Cells["orig"].ToolTipText = orig;
            }

            var ini = Files.ReadIni();
            string m;
            tagsOn.Checked = !(ini.TryGetValue("tag_mode", out m) && m.Trim().ToLowerInvariant() == "off");
            string lg;
            leaguesOn.Checked = !(ini.TryGetValue("leagues", out lg) && lg.Trim().ToLowerInvariant() == "off");
            tagsGrid.Enabled = tagsOn.Checked;
            compGrid.Enabled = leaguesOn.Checked;
            resetComp.Enabled = leaguesOn.Checked;

            int nTeams = teams.Count, nComp = compGrid.Rows.Count;
            if (nTeams == 0 && nComp == 0)
                SetStatus(delegate { return L.F("st_empty", L.S("reload")); });
            else
                SetStatus(delegate { return L.F("st_found", nTeams, nComp); });
            FilterTeams();
        }

        void FilterTeams()
        {
            string q = search.Text.Trim();
            foreach (DataGridViewRow row in tagsGrid.Rows)
            {
                string team = Convert.ToString(row.Cells["team"].Value);
                row.Visible = q.Length == 0 || team.IndexOf(q, StringComparison.CurrentCultureIgnoreCase) >= 0;
            }
        }

        void TagChanged(object sender, DataGridViewCellEventArgs e)
        {
            if (e.RowIndex < 0 || tagsGrid.Columns[e.ColumnIndex].Name != "tag") return;
            var cell = tagsGrid.Rows[e.RowIndex].Cells["tag"];
            string tag = Convert.ToString(cell.Value).Trim();
            bool ok = Rules.ValidTag(tag);
            cell.Style.BackColor = ok ? Color.White : Color.MistyRose;
            cell.Style.ForeColor = Color.Black;
            tagsGrid.Rows[e.RowIndex].Cells["preview"].Value = ok ? tag + " Player" : L.S("invalid_preview");
        }

        void ResetTags()
        {
            foreach (DataGridViewRow row in tagsGrid.Rows)
                row.Cells["tag"].Value = Rules.DefaultTag(Convert.ToString(row.Cells["team"].Value));
            SetStatus(delegate { return L.F("st_reset_tags", L.S("save")); });
        }

        void ResetCompetitions()
        {
            foreach (DataGridViewRow row in compGrid.Rows)
                row.Cells["new"].Value = Rules.DefaultCompetition(Convert.ToString(row.Cells["orig"].Tag));
            SetStatus(delegate { return L.F("st_reset_comp", L.S("save")); });
        }

        /// <summary>Grava tudo; false se alguma tag for inválida ou der erro.</summary>
        bool SaveAll()
        {
            tagsGrid.EndEdit();
            compGrid.EndEdit();

            var bad = new List<string>();
            var tagRows = new List<string[]>();
            foreach (DataGridViewRow row in tagsGrid.Rows)
            {
                string team = Convert.ToString(row.Cells["team"].Value);
                string tag = Convert.ToString(row.Cells["tag"].Value).Trim();
                if (!Rules.ValidTag(tag)) { bad.Add(team); continue; }
                // Só grava o que difere da padrão: assim a padrão segue a regra do mod.
                if (tag != Rules.DefaultTag(team)) tagRows.Add(new[] { team, tag });
            }
            if (bad.Count > 0)
            {
                MessageBox.Show(this, L.S("bad_tags") + "\n\n" + string.Join("\n", bad.Take(15).ToArray()),
                    L.S("bad_title"), MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return false;
            }

            var compRows = new List<string[]>();
            foreach (DataGridViewRow row in compGrid.Rows)
                compRows.Add(new[] { Convert.ToString(row.Cells["orig"].Tag), Convert.ToString(row.Cells["new"].Value).Trim() });

            try
            {
                Files.WriteTsv("tags.tsv", "nome_do_time\tTAG  (gerado pelo TFM2NamesEditor)", tagRows);
                Files.WriteTsv("competitions.tsv", "nome_original\tnome_novo  (vazio = manter)", compRows);
                Directory.CreateDirectory(Files.Dir);
                // Preserva probe_key se o usuário tiver mudado à mão.
                var ini = Files.ReadIni();
                string probe;
                if (!ini.TryGetValue("probe_key", out probe) || probe.Length == 0) probe = "F9";
                File.WriteAllText(Files.P("config.ini"),
                    "# tag_mode: ui = tags só no ban/pick e na partida (padrão) | off = sem tags\n" +
                    "# leagues: on = nomes reais das ligas | off = devolve os nomes originais\n" +
                    "# lang: pt | en | ko | zh (idioma do editor)\n" +
                    "tag_mode=" + (tagsOn.Checked ? "ui" : "off") + "\nleagues=" + (leaguesOn.Checked ? "on" : "off") + "\nprobe_key=" + probe + "\nlang=" + L.Lang + "\n", new UTF8Encoding(false));
                foreach (DataGridViewRow row in tagsGrid.Rows) row.Cells["tag"].Style.ForeColor = Color.Black;
                SetStatus(delegate { return L.S("st_saved"); });
                return true;
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, L.F("save_error", Files.Dir) + "\n\n" + ex.Message, L.S("error_title"), MessageBoxButtons.OK, MessageBoxIcon.Error);
                return false;
            }
        }
    }

    static class Program
    {
        [STAThread]
        static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new MainForm());
        }
    }
}
