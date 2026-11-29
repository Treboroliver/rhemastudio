# Créditos dos dados de versificação

Os dados de versificação em `tvtms-table.json` são derivados de **TVTMS — Translators Versification Traditions with Methodology for Standardisation for Eng+Heb+Lat+Grk+Others**, criados por **STEP Bible** ([www.STEPBible.org](https://www.STEPBible.org)) com base em trabalho na **Tyndale House Cambridge** ([www.tyndalehouse.com](https://www.tyndalehouse.com)).

- **Fonte original:** [STEPBible/STEPBible-Data](https://github.com/STEPBible/STEPBible-Data) (`Versification/`)
- **Licença:** Creative Commons Attribution 4.0 International (**CC BY 4.0**)

## Alterações registradas nos dados

1. Conversão da seção `1) CONDENSED VERSION` do arquivo tabular TVTMS para JSON compacto (`tvtms-table.json`) contendo apenas os 66 livros canônicos (seções deuterocanônicas/apócrifas foram omitidas).
2. Normalização dos nomes de colunas para as tradições (`English`, `Hebrew`, `Latin`, `Greek` e variantes `Other(...)` como `NRSV` e `ESV`).
3. Preservação da semântica de mapeamentos 1:1, um-para-muitos, intervalos, fusões (`Absent [=Ref]`), omissões (`Absent`) e condições de detecção (`Last`, `Exist`, `NotExist`, `TextBeforeV1`, `>`, `<`).
