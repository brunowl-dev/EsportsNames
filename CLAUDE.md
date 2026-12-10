# TFM2 Esports Names — contexto para o Claude Code

Mod para **Teamfight Manager 2** (Team Samoyed), API nativa *stable* em Rust, + um editor
`.exe` em C# (WinForms, .NET Framework 4). Docs oficiais:
https://github.com/teamsamoyed/TeamfightManager2Mod (ler `docs/stable-api-reference.md`).

## O que o mod faz (requisitos do autor)

1. **Tags de time nos nicks**: `CLD Player`. Vale para **todos os times**.
   - Tag padrão = 4 primeiras letras/dígitos do nome do time, maiúsculas (`CLAUDE` → `CLAU`).
   - O jogador troca a tag no editor (1 a 4 caracteres; `MAX_TAG` em `core.rs`). O editor só grava
     em `tags.tsv` as tags diferentes da padrão.
   - **Só na seleção de campeões (ban/pick) e na partida.** Gerenciamento, elenco, resultado etc.
     ficam com o nome normal.
   - Tem que funcionar com **qualquer database**: o mod escaneia o save, não tem lista fixa.
2. **Nomes de campeonatos**: KR DIV 1 → LCK, Masters → Mid-Season Invitational, Champions → Worlds,
   etc. (lista completa em `src/core.rs`, `DEFAULT_COMPETITIONS`; Challengers Eastern/Western
   ficam iguais). Editável no mesmo `.exe`.

Inspiração: o mod "Lane Lock" (Workshop 3823320918) faz DLL + `LaneRulesEditor.exe` que conversam
por arquivo de config; a DLL também despeja dados do jogo para o exe ler.

## Arquitetura

```
mod/tfm2_esports_names/      <- pasta do mod (nome = mod id)
  Cargo.toml                 <- depende de ../mod-api-stable
  mod.mod_info
  src/core.rs                <- lógica pura, com testes (cargo test funciona sem o jogo)
  src/lib.rs                 <- tudo que chama a API do jogo
  TFM2NamesEditor.exe        <- copiado pelo editor/build.bat
editor/
  TFM2NamesEditor.cs         <- C# 5 (sem $"", sem ?.) — compila com o csc do Windows.
                                Interface em pt/en/ko/zh (classe `L`); textos novos vão nos 4.
  build.bat
```

Comunicação mod ⇄ editor: arquivos TSV UTF-8 em `%APPDATA%\TFM2EsportsNames\`
(formato descrito no topo de `core.rs`). Log do mod: `mod.log` na mesma pasta.
Log do jogo: `%APPDATA%\TeamSamoyed\TeamfightManager2\data\log.log` (panics aparecem lá).

- **Cliente** (`StableExtension::post_update`): a cada 30 s grava `scan_teams.tsv`; detecta a
  entrada/saída da cena `ClientSceneKindV1::Match`; no modo `ui` reescreve os labels da tela da
  partida (`ui_text`/`ui_set_text`) inserindo a tag antes de cada nome de atleta. F9 = sonda.
- **Servidor** (`StableServerExtension`): guarda o nome original de cada liga/torneio no save do
  mod (`orig_comp_*`), grava `scan_competitions.tsv` e renomeia com `record_set_string(..., "name")`.
  Reaplica quando `competitions.tsv` muda (checado em `after_management_tick`).
- **Modo `record`** (plano B das tags): ao entrar na partida o cliente manda `tags_on`, o servidor
  renomeia os atletas (guardando o original em `orig_ath_*`); `tags_off` restaura; `on_server_start`
  restaura sobras se o jogo fechou no meio.

## Estado: publicado no Workshop (item 3854105761), v1.0.0 testada pelo Workshop em 2026-12-10

Compilado contra `mod-api-stable` do jogo 0.8.0 (ABI 13) em 2026-12-10: zero erros, zero avisos,
7 testes passando. A DLL exporta `tfm2_mod_entry_stable`/`tfm2_mod_required_abi_level` e só importa
DLLs do Windows. Toolchain: Rust stable **GNU** (`x86_64-pc-windows-gnu`), porque a máquina não tem
o MSVC Build Tools. `mod.mod_info` ganhou `mod_type: native` e `contains_code: true` (do template).

Resolvidos pelo SDK real: `set_extension`/`set_server_extension` recebem `impl Trait` (sem `Box`);
`athlete_name`, `team_name`, `record_get_string`, `save_get_string` devolvem `Option<String>`;
caminhos de UI são ids unidos por ponto (`body.popup.close`), raiz = `""`.

Confirmado pelo F9 no jogo (save com database customizada, 120 times, 1185 atletas):

- **Time do atleta**: `contract.InContract.team_id` no registro `Athlete` (agente livre não tem).
- **Cenas**: gerenciamento = `ClientSceneKindV1::Main`; ban/pick = `Match`; partida = `InGame`.
  Tags ligadas só em `Match` e `InGame`.
- **Labels com nomes**: BP `main.blue_picks.pick_slot_N.{wait,in_turn,done}.name`, popups
  `...popup.header.name`; partida `ingame.{wide,center}_data.camera_buttons.<lane>.<side>_player.text`
  (`"Lv.2 Sinatra (F1)"`), `ingame.strategy_info...`, `ingame.player_detail...`. Nomes podem ter
  espaço no fim (`"Junhao "`).
- **Times da partida na tela**: BP `main.bottom.{blue,red}_side.name`; partida
  `ingame.header.{blue,red}_info.team_name`. O mod só marca atletas desses dois times (marcar os
  1185 do save quebrou "Ei Nerd Esports" → "Ei Nerd FEN Esports", porque existe atleta "Esports")
  e nunca reescreve um label cujo texto é nome de time.
- **Desempenho**: varrer a árvore de UI (3–4 mil nós no BP/partida, várias chamadas FFI por nó)
  trava o jogo, mesmo a cada 2 s. O mod NÃO varre mais: lê uma lista fixa de caminhos
  (`fixed_name_paths` + `dynamic_name_paths` para os popups `view_detail_<id>`) todo frame.
  Label novo com nome de jogador = achar no F9 e adicionar na lista. O `mod.log` tem uma linha
  `perf:` a cada 10 s e o tempo de `elencos montados`.
- **Campeonatos**: `League`/`Tournament` têm `name` (interno: `TACK`, `TACC2`, `Masters`…) e
  `full_name` (chave i18n `#asset/base/text/ui?league.tack`, `...?tournament.masters`). **A tela
  mostra `full_name`**, então o mod troca os dois (originais em `orig_comp_*` / `orig_full_*`).
  Códigos: TAC + K/C/E/A/S/J (+`2` = 2ª divisão). A grade de ligas fica em `LeagueCompetition`
  /`TournamentCompetition` (não têm nome).

- **Modo `record` (renomear no save ao entrar no BP) NÃO funciona**: o jogo copia os nomes ao
  montar a partida, antes do BP; BP, bonecos e kill não mudaram. E travou ~0,8 s (1104 escritas).
- **Notificação de abate** (funcionando): `ingame.kills.kill_log` só tem imagens (sem nome). A
  mensagem central `ingame.center_log.message.text` é a chave `match.log.kill` =
  `"{Killer} has slain {Killed}!"`; os argumentos não aparecem no estado do nó. `KillWatcher`
  (match hook, só leitura, só na simulação da tela via `sim_origin`) copia o kill log inteiro para
  `KILLS` (o kill log do jogo é limitado: contar entradas congelava). **A simulação roda muito à
  frente da tela** (relógio 4:11 com a simulação em 20:14: a partida é pré-calculada), então o
  cliente escolhe o abate pelo relógio `ingame.header.game_time.value` (60 ticks/s) e monta o texto
  com `player_detail.data.<rota>.<lado>_player.name`. `killer_team` 0 = azul (confirmado).
- **Objetivos/torres**: chaves `match.log.blue_*`/`red_*` (`"<#cor>Blue Team<> has slain Serpen!"`,
  `"...'s turret has been destroyed!"`): o trecho colorido vira o nome COMPLETO do time (pedido
  do autor; nas kills de jogador é a tag).
- **Liga/desliga e restauração**: `config.ini` tem `tag_mode=ui|off` e `leagues=on|off`. Com
  `leagues=off` o servidor devolve `name`/`full_name` originais (de `orig_comp_*`/`orig_full_*`) ao
  carregar o save ou quando config.ini/competitions.tsv mudam (checado no tick). O editor tem as duas
  caixas e o botão "Restaurar nomes originais" (= desmarca ligas + salva). Times/atletas nunca são
  gravados no save no modo `ui`, então não há o que restaurar deles.
- **Chat da partida** (`ingame.chat_list`): o autor quer SEM tag.
- **Nome na tela no editor**: o cliente grava `scan_competition_names.tsv` (tipo, id, nome interno,
  `i18n(full_name original)`); o editor mostra esse nome e usa o interno (no `Tag` da célula) como
  chave em `competitions.tsv`. Só o cliente tem `i18n`.
- **Publicação**: no TFM2ModUploader, escolher a pasta INSTALADA (`<jogo>\mods\tfm2_esports_names`,
  4 arquivos, com `preview.png`, que é a imagem do Workshop; o uploader cria `mod.workshop_id` = item 3854105761, que o install.bat não toca), não a pasta do código (tem `target/` com caminhos da máquina). Texto do Workshop em
  `WORKSHOP.md`. Os binários foram conferidos: sem caminhos absolutos nem dados pessoais.

Ainda abertos:

- Confirmar que a mensagem de kill montada aparece certa (nomes, lado, ícones no lugar).
- **Nicks em cima dos bonecos: sem solução (decidido deixar como está).** O jogo desenha a partir
  de uma cópia dos dados no CLIENTE, que só sincroniza com o servidor em certos momentos (fim da
  partida, virada do dia). Testado `tag_mode=early` (renomear os 2 times no save ao entrar na
  escalação, achando a partida de hoje em `MatchNormal/MatchPractice` por `date` + `team1/2.Normal`):
  BP/partida sem tag, e o gerenciamento mostrou as tags depois da partida até o dia virar.
  Checagem de sujeira: 0 ocorrências. O modo ficou no código mas fora do editor.

## Como testar (loop)

1. `install.bat` (na raiz): copia o SDK do jogo para `mod/mod-api-stable` se faltar, roda
   `cargo test` + `cargo build --release`, compila o editor e copia DLL + `mod.mod_info` + exe para
   `<jogo>\mods\tfm2_esports_names\`. Pasta padrão do jogo:
   `C:\Program Files (x86)\Steam\steamapps\common\Teamfight Manager2` (ou passe como argumento).
   Cargo fica em `%USERPROFILE%\.cargo\bin` (pode não estar no PATH de shells antigos).
2. Ativar o mod no menu Mods do jogo.
3. No jogo: carregar um save → apertar **F9** no gerenciamento, no ban/pick e na partida.
   Cada F9 sobrescreve `%APPDATA%\TFM2EsportsNames\probe.txt` — copiar entre um e outro
   (ex.: `probe_bp.txt`, `probe_match.txt`) e ler para resolver os itens abertos acima.
4. Publicar com `TFM2ModUploader.exe` (ele compila o Rust sozinho se achar o SDK).

## Regras da API para não esquecer

- Panic dentro de callback **desativa o mod**: nada de `unwrap`/`expect` nos hooks.
- Escrita de UI não funciona em `pre_render`/`post_render`; fazer tudo em `post_update`.
- Handlers de evento de UI não têm acesso a save/rede/dados.
- Escritas em registro são validadas: se `record_set_string` devolver `false`, o caminho/valor
  foi rejeitado.
