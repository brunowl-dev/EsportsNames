# TFM2 Esports Names — contexto para o Claude Code

Mod para **Teamfight Manager 2** (Team Samoyed), API nativa *stable* em Rust, + um editor
`.exe` em C# (WinForms, .NET Framework 4). Docs oficiais:
https://github.com/teamsamoyed/TeamfightManager2Mod (ler `docs/stable-api-reference.md`).

## O que o mod faz (requisitos do autor)

1. **Tags de time nos nicks**: `CLD Player`. Vale para **todos os times**.
   - Tag padrão = 3 primeiras letras/dígitos do nome do time, maiúsculas (`CLAUDE` → `CLA`).
   - O jogador troca a tag no editor (1 a 3 caracteres).
   - **Só dentro da partida.** Seleção de campeões (ban/pick), gerenciamento, elenco etc. ficam
     com o nome normal.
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
  TFM2NamesEditor.cs         <- C# 5 (sem $"", sem ?.) — compila com o csc do Windows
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

## Estado: RASCUNHO, nunca compilado contra o SDK real

O código foi escrito na nuvem só com a documentação. Foi checado contra um *stub* do SDK com as
assinaturas inferidas, e `core.rs` tem 7 testes passando. **Primeira tarefa: compilar contra o SDK
real e corrigir assinaturas.** Pontos marcados com `// VERIFICAR` em `lib.rs`:

1. `set_extension` / `set_server_extension` — talvez recebam `Box`.
2. Tipos de retorno de `athlete_name`, `team_name`, `record_get_string`, `save_get_string`
   (podem ser `StrV1`/`&str`; o código usa `.to_string()` para tolerar).
3. **Caminho do time dentro do registro do atleta** (ou lista de atletas dentro do time):
   desconhecido. O código tenta `team`, `team_id`, `contract.team`, `contract.team_id` e depois
   `athletes`/`roster`/... no time. Confirmar com a sonda.
4. **Ban/pick fica dentro de `ClientSceneKindV1::Match`?** Se ficar, as tags vão aparecer no BP,
   o que o autor NÃO quer. Achar na árvore de UI um nó que só existe no BP e pular a reescrita
   enquanto ele existir/estiver visível.
5. Os nomes de liga podem ser chaves i18n (`#asset/base/text/...?...`), não texto. `norm_key`
   já tenta tratar isso; confirmar com a sonda e, se precisar, resolver o texto exibido.
6. Os nomes acima das cabeças dos campeões (`Lv.8 Konseki`) podem ser desenhados pelo renderer,
   não por labels de UI. Se o modo `ui` não pegar esses, testar o modo `record`
   (`tag_mode=record` em `config.ini`) e ver se o jogo lê o nome atualizado na partida.

## Como testar (loop)

1. Copiar `<pasta do jogo>\mod-sdk-stable\mod-api-stable` para `mod/mod-api-stable`.
2. `cd mod/tfm2_esports_names && cargo test && cargo build --release`.
3. Copiar `target/release/tfm2_esports_names.dll` + `mod.mod_info` (+ o exe) para
   `<pasta do jogo>\mods\tfm2_esports_names\`. Ativar o mod no menu Mods.
4. `editor\build.bat` gera o `TFM2NamesEditor.exe`.
5. No jogo: carregar um save → apertar **F9** no gerenciamento, no ban/pick e na partida.
   Cada F9 sobrescreve `%APPDATA%\TFM2EsportsNames\probe.txt` — copiar entre um e outro
   (ex.: `probe_bp.txt`, `probe_match.txt`) e ler para resolver os itens 3–6.
6. Publicar com `TFM2ModUploader.exe` (ele compila o Rust sozinho se achar o SDK).

## Regras da API para não esquecer

- Panic dentro de callback **desativa o mod**: nada de `unwrap`/`expect` nos hooks.
- Escrita de UI não funciona em `pre_render`/`post_render`; fazer tudo em `post_update`.
- Handlers de evento de UI não têm acesso a save/rede/dados.
- Escritas em registro são validadas: se `record_set_string` devolver `false`, o caminho/valor
  foi rejeitado.
