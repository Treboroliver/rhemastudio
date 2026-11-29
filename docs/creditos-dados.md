# Créditos de Dados Externos

## Versificação bíblica (TVTMS)

- **Fonte:** **STEP Bible** ([www.STEPBible.org](https://www.STEPBible.org)) — repositório [STEPBible/STEPBible-Data](https://github.com/STEPBible/STEPBible-Data) (`Versification/TVTMS - Translators Versification Traditions with Methodology for Standardisation for Eng+Heb+Lat+Grk+Others - STEPBible.org CC BY.txt`), com base em trabalho na **Tyndale House Cambridge** ([www.tyndalehouse.com](https://www.tyndalehouse.com)).
- **Licença:** Creative Commons Attribution 4.0 International (**CC BY 4.0**).
- **Arquivo derivado no repositório:** `crates/rhema-versification/data/tvtms-table.json` (com `crates/rhema-versification/data/CREDITS.md`).

### Alterações realizadas nos dados

1. Extração exclusiva da seção `1) CONDENSED VERSION` para JSON compacto (`tvtms-table.json`), mantendo apenas os 66 livros canônicos (seções deuterocanônicas/apócrifas foram omitidas).
2. Normalização dos cabeçalhos de colunas para `Tradition` (`English`, `Hebrew`, `Latin`, `Greek`, `Other(...)`).
3. Preservação integral das regras de mapeamento (`OneToOne`, `SubdividedVerse`, `MergedPrevVerse`, `MergedFollVerse`, `Absent`, `Absent [=Ref]`) e condições de detecção (`Last`, `Exist`, `NotExist`, `TextBeforeV1`, `>`, `<`).
