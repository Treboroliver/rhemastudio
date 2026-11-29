# Pendências conhecidas

- Links RVF "interno", "arquivo" e "outro" do VidaNova não são clicáveis.
- Link `tw://dct.` do Strong_AMG2 está inerte.
- Sinais `<` e `>` da ARA+ (marca de texto disputado) aparecem como caracteres.
- M3.7: teste de fluxo completo (Playwright).
- Módulos `.gbk` e `.dev` não são suportados.
- Ctrl+B agora alterna o painel de estudo; a biblioteca ficou sem atalho.
- Ordem dos léxicos sem interface.
- Limite de 6 leitores abertos.
- Chips de referência cruzada (M4b) sem fonte de dados confirmada (tag `<RX>` nunca observada).
- Estilos de parágrafo (alinhamento) do RVF não aproveitados.
- Módulos protegidos (acf2007, LTT2009, LTT2015, Mickelson) nunca serão lidos, por política.
- Nome do produto (RhemaStudio) precisa de checagem de marca.
- Ctrl+Enter insere só um versículo (a faixa selecionada ainda não existe); "/Jo 3:16-18" usa a primeira faixa.
- Teste de 1.000 blocos da UI é lento e fica fora da suíte padrão (`RHEMA_SLOW_TESTS=1`).
- Busca lexical sem stemming: "amor" não encontra "amores" e "amores" não encontra "amor" (apenas correspondência sem acentos).
- Decodificador HTML (`convert_html`) extrai texto e parágrafos sem preservar formatação inline (negrito, itálico, links).
- Índice reverso palavra → Strong tokeniza apenas palavras latinas; Bíblias originais com Strong (`tr(gr).nt`, `tra.nt`, `tanakh+.ot`) não entram no índice reverso.
- Alguns módulos têm entradas com `content.data IS NULL` no próprio arquivo (`VINE`, `EnciclopédiaTematica`, `DChamplin`, `NDT`), exibidas como verbete vazio (`entry_empty`).
- Módulos híbridos (`rel_refs`: livro com tabela de ligações entre tópicos e versículos/faixas bíblicas) estão fora do escopo atual.
- Módulos devocionais (`devotion`: entradas diárias indexadas por mês e dia) estão fora do escopo atual.
- Módulos de mapas (`config.type=4`: imagens/mapas e regiões interativas) estão fora do escopo atual.
- Criação e edição de módulos próprios (geração de novos `.twm`/`.ont` no formato oficial) estão fora do escopo atual.

## Ideias futuras (pedidas por Robert)

- Conversor e criador de módulos (gerar módulos próprios, incluindo conversão de outros formatos).
- Notas ao texto exibidas como ícones ao lado do versículo, da palavra (ancorada em módulo, versículo e posição da palavra nas Bíblias com Strong) ou do texto comentado.
- Painel de contexto ao clicar numa palavra, com atalhos de consulta por léxico (Louw-Nida e outros), pesquisa e cópia de referência.
- Mapa de versificação entre Bíblias (diferenças de numeração entre traduções, ex.: Ap 12, 1Sm 20, 1Rs 22, 2Co 13; hoje cada Bíblia usa sua própria numeração no índice de ocorrências).
- Filtro de idiomas ativos do índice de ocorrências nas configurações da interface (hoje fixo em português, grego e hebraico por padrão).
- Proposta para decisão do autor: embutir fontes de licença livre (OFL), como Gentium Plus (grego politônico) e SBL Hebrew / Noto Serif Hebrew (hebraico com vogais e cantilação), acompanhadas dos respectivos arquivos de licença OFL; hoje o app usa apenas fontes já presentes no sistema ou instaladas pelo theWord (Cardo, Gentium, SBL, Ezra SIL, Noto Serif Hebrew, David Libre, Times New Roman).
- Bíblia com números Strong a partir de texto marcado.
- Sugestão de marcações Strong via índice reverso, sempre com revisão humana.
- Imagens embutidas em RTF na exportação `.twm` (hoje omitidas com aviso e contagem).
- Exportação de livros gerais (`--kind book` / `.gbk.twm`).
- Validação manual dos módulos `.twm` gerados diretamente no software theWord.
- Morfologia nas Bíblias: códigos Robinson (`<WT...>` de KJFiel+ e bizinterlinear.nt) já são decodificados via dicionários `morph=1` do usuário; decodificadores de morfologia para o esquema do AT da `ACF 2011+` e do `BSB Interlinear` exibem o código cru até existir dicionário `morph=1` compatível.
- Alinhamento por posição em "Palavras do versículo" quando o mesmo número Strong cobre várias palavras distintas no texto traduzido (hoje consome a primeira palavra portuguesa disponível na ordem do versículo).
- Editor de documentos (Nível 2 / futuro): paginação real (A4/Carta), cabeçalho e rodapé com numeração de página, sumário automático e importação de `.docx` para documento rico.
- Mapa de versificação entre Bíblias na troca de tradução de citações (ex.: Ap 12:18 ausente na tabela canônica KJV de 17 versículos; hoje mantém o texto salvo com selo).
- Notas de rodapé no editor de documentos ficam para o marco E4c.
- Cartão de morfologia na aba Léxico ainda exibe códigos RTF crus em alguns dicionários de morfologia (será ajustado posteriormente).
- Alinhar colunas paralelas do leitor pela versificação.
- Tela de Créditos no app (incluindo atribuições CC BY 4.0 como STEP Bible).
- Importar TAHOT e TAGNT como Bíblias originais abertas.
- Códigos de morfologia do hebraico com rótulos em português.
