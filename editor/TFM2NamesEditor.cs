// TFM2 Esports Names — editor de tags e nomes de campeonatos.
// Compila com o csc do .NET Framework 4 que já vem no Windows (ver build.bat).
// Mantido em C# 5 (sem $"", sem ?.) para funcionar com esse compilador.
//
// Lê o que o mod escaneou do save e grava os arquivos que o mod aplica:
//   %APPDATA%\TFM2EsportsNames\scan_teams.tsv         (mod -> editor)
//   %APPDATA%\TFM2EsportsNames\scan_competitions.tsv  (mod -> editor)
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
        public static string DefaultTag(string team)
        {
            var sb = new StringBuilder();
            foreach (char c in team)
            {
                if (char.IsLetterOrDigit(c)) sb.Append(char.ToUpperInvariant(c));
                if (sb.Length == 3) break;
            }
            return sb.ToString();
        }

        public static bool ValidTag(string t)
        {
            t = (t ?? "").Trim();
            return t.Length >= 1 && t.Length <= 3 && !t.Any(c => char.IsWhiteSpace(c));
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
        };

        public static string DefaultCompetition(string original)
        {
            string k = NormKey(original);
            for (int i = 0; i < DefaultCompetitions.GetLength(0); i++)
                if (NormKey(DefaultCompetitions[i, 0]) == k) return DefaultCompetitions[i, 1];
            return "";
        }
    }

    class MainForm : Form
    {
        readonly DataGridView tagsGrid = new DataGridView();
        readonly DataGridView compGrid = new DataGridView();
        readonly TextBox search = new TextBox();
        readonly ComboBox mode = new ComboBox();
        readonly Label status = new Label();

        public MainForm()
        {
            Text = "TFM2 Esports Names — Tags & Campeonatos";
            Size = new Size(760, 640);
            MinimumSize = new Size(560, 420);
            StartPosition = FormStartPosition.CenterScreen;
            Font = new Font("Segoe UI", 9.5f);

            var tabs = new TabControl { Dock = DockStyle.Fill };
            var tTags = new TabPage("Tags dos times");
            var tComp = new TabPage("Campeonatos");
            tabs.TabPages.Add(tTags);
            tabs.TabPages.Add(tComp);

            // ---- aba tags
            var topTags = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 36, Padding = new Padding(4) };
            topTags.Controls.Add(new Label { Text = "Buscar time:", AutoSize = true, Margin = new Padding(3, 8, 3, 3) });
            search.Width = 220;
            search.TextChanged += delegate { FilterTeams(); };
            topTags.Controls.Add(search);
            var resetTags = new Button { Text = "Restaurar tags padrão", AutoSize = true };
            resetTags.Click += delegate { ResetTags(); };
            topTags.Controls.Add(resetTags);

            SetupGrid(tagsGrid);
            tagsGrid.Columns.Add(Col("team", "Time", true, 60));
            tagsGrid.Columns.Add(Col("tag", "TAG (1–3)", false, 15));
            tagsGrid.Columns.Add(Col("preview", "Na partida fica", true, 25));
            tagsGrid.CellValueChanged += TagChanged;
            tTags.Controls.Add(tagsGrid);
            tTags.Controls.Add(topTags);

            // ---- aba campeonatos
            var topComp = new FlowLayoutPanel { Dock = DockStyle.Top, Height = 36, Padding = new Padding(4) };
            var resetComp = new Button { Text = "Restaurar nomes padrão (LCK, LPL...)", AutoSize = true };
            resetComp.Click += delegate { ResetCompetitions(); };
            topComp.Controls.Add(resetComp);
            topComp.Controls.Add(new Label { Text = "Deixe em branco para manter o nome original.", AutoSize = true, Margin = new Padding(8, 8, 3, 3) });

            SetupGrid(compGrid);
            compGrid.Columns.Add(Col("kind", "Tipo", true, 15));
            compGrid.Columns.Add(Col("orig", "Nome no jogo", true, 40));
            compGrid.Columns.Add(Col("new", "Novo nome", false, 45));
            tComp.Controls.Add(compGrid);
            tComp.Controls.Add(topComp);

            // ---- rodapé
            var bottom = new FlowLayoutPanel { Dock = DockStyle.Bottom, Height = 40, Padding = new Padding(4), FlowDirection = FlowDirection.LeftToRight };
            var save = new Button { Text = "Salvar", AutoSize = true, Font = new Font(Font, FontStyle.Bold) };
            save.Click += delegate { SaveAll(); };
            var reload = new Button { Text = "Recarregar scan", AutoSize = true };
            reload.Click += delegate { LoadAll(); };
            var openDir = new Button { Text = "Abrir pasta", AutoSize = true };
            openDir.Click += delegate { Directory.CreateDirectory(Files.Dir); System.Diagnostics.Process.Start(Files.Dir); };
            mode.DropDownStyle = ComboBoxStyle.DropDownList;
            mode.Items.AddRange(new object[] { "ui", "record", "off" });
            mode.Width = 80;
            bottom.Controls.Add(save);
            bottom.Controls.Add(reload);
            bottom.Controls.Add(openDir);
            bottom.Controls.Add(new Label { Text = "Modo das tags:", AutoSize = true, Margin = new Padding(12, 9, 3, 3) });
            bottom.Controls.Add(mode);

            status.Dock = DockStyle.Bottom;
            status.Height = 24;
            status.Padding = new Padding(6, 4, 6, 0);

            Controls.Add(tabs);
            Controls.Add(bottom);
            Controls.Add(status);

            LoadAll();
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

        static DataGridViewTextBoxColumn Col(string name, string header, bool ro, int weight)
        {
            return new DataGridViewTextBoxColumn { Name = name, HeaderText = header, ReadOnly = ro, FillWeight = weight };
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
            var seen = new HashSet<string>();
            foreach (var r in Files.ReadTsv("scan_competitions.tsv").Where(r => r.Length >= 3))
            {
                string orig = r[2].Trim();
                if (!seen.Add(Rules.NormKey(orig))) continue;
                string kind = r[0] == "League" ? "Liga" : r[0] == "Tournament" ? "Torneio" : r[0];
                string nw;
                if (!savedComp.TryGetValue(Rules.NormKey(orig), out nw)) nw = Rules.DefaultCompetition(orig);
                compGrid.Rows.Add(kind, orig, nw);
            }

            var ini = Files.ReadIni();
            string m;
            mode.SelectedItem = ini.TryGetValue("tag_mode", out m) && mode.Items.Contains(m.ToLowerInvariant()) ? m.ToLowerInvariant() : "ui";

            if (teams.Count == 0 && compGrid.Rows.Count == 0)
                status.Text = "Nada escaneado ainda. Ative o mod, abra o jogo e carregue um save; depois clique em \"Recarregar scan\".";
            else
                status.Text = string.Format("{0} times e {1} campeonatos encontrados no seu save.", teams.Count, compGrid.Rows.Count);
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
            tagsGrid.Rows[e.RowIndex].Cells["preview"].Value = ok ? tag + " Player" : "(tag inválida)";
        }

        void ResetTags()
        {
            foreach (DataGridViewRow row in tagsGrid.Rows)
                row.Cells["tag"].Value = Rules.DefaultTag(Convert.ToString(row.Cells["team"].Value));
            status.Text = "Tags voltaram para as 3 primeiras letras. Clique em Salvar para aplicar.";
        }

        void ResetCompetitions()
        {
            foreach (DataGridViewRow row in compGrid.Rows)
                row.Cells["new"].Value = Rules.DefaultCompetition(Convert.ToString(row.Cells["orig"].Value));
            status.Text = "Nomes padrão restaurados. Clique em Salvar para aplicar.";
        }

        void SaveAll()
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
                tagRows.Add(new[] { team, tag });
            }
            if (bad.Count > 0)
            {
                MessageBox.Show(this, "Estas tags precisam ter de 1 a 3 caracteres, sem espaço:\n\n" + string.Join("\n", bad.Take(15).ToArray()),
                    "Tag inválida", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            var compRows = new List<string[]>();
            foreach (DataGridViewRow row in compGrid.Rows)
                compRows.Add(new[] { Convert.ToString(row.Cells["orig"].Value), Convert.ToString(row.Cells["new"].Value).Trim() });

            try
            {
                Files.WriteTsv("tags.tsv", "nome_do_time\tTAG  (gerado pelo TFM2NamesEditor)", tagRows);
                Files.WriteTsv("competitions.tsv", "nome_original\tnome_novo  (vazio = manter)", compRows);
                Directory.CreateDirectory(Files.Dir);
                File.WriteAllText(Files.P("config.ini"),
                    "# ui = troca o texto só na tela da partida | record = renomeia os atletas durante a partida | off\n" +
                    "tag_mode=" + mode.SelectedItem + "\nprobe_key=F9\n", new UTF8Encoding(false));
                foreach (DataGridViewRow row in tagsGrid.Rows) row.Cells["tag"].Style.ForeColor = Color.Black;
                status.Text = "Salvo! Tags valem na próxima partida; campeonatos mudam quando o dia avançar no jogo.";
            }
            catch (Exception ex)
            {
                MessageBox.Show(this, "Não consegui salvar em " + Files.Dir + "\n\n" + ex.Message, "Erro", MessageBoxButtons.OK, MessageBoxIcon.Error);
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
