//! Abertura Andreunix: o mesmo splash e a mesma assinatura sonora em todos os apps.
//!
//! Fonte única: `rust/abertura.rs` em `andreunix-abertura`. Cada app guarda uma cópia idêntica em
//! `src/ui/abertura.rs` e o WAV em `assets/abertura/andreunix.wav`. Especificação: `ABERTURA.md`.
//! Não depende de nada do app: só `eframe::egui`, `std` e `PlaySoundW` da winmm.

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Stroke, Vec2};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Duração total da abertura, em segundos. Depois disso `mostrar` devolve `false` e não desenha mais.
pub const DURACAO: f64 = 2.9;
/// Um clique ou Esc leva a abertura até este instante; é também o último em que pular ainda vale.
const PULO_ATE: f64 = 2.30;

// Cores fixas da marca Andreunix. A cor de destaque de cada app vem de `Marca`.
const FUNDO: Color32 = Color32::from_rgb(0x18, 0x20, 0x26);
const CREME: Color32 = Color32::from_rgb(0xF5, 0xF2, 0xEB);
const AMBAR: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
const LINHA: Color32 = Color32::from_rgb(50, 64, 75);
const LINHA_ALTA: Color32 = Color32::from_rgb(72, 94, 110);
const TEXTO_2: Color32 = Color32::from_rgb(180, 186, 188);
const TEXTO_3: Color32 = Color32::from_rgb(128, 138, 145);

/// Conteúdo some entre estes dois instantes.
const FADE_START: f64 = 2.30;
const FADE_END: f64 = 2.45;
/// Colunas da cobertura: a primeira sobe em 2,45 s, cada uma 0,016 s depois da anterior.
const COVER_START: f64 = 2.45;
const COVER_STEP: f64 = 0.016;
const COVER_RISE: f64 = 0.25;
const COLUMNS: usize = 12;

/// Blocos: 3 × 3 × 3. O bloco `i` começa em 0,10 + 0,032 × i e leva 0,42 s.
const BLOCKS: usize = 27;
const BLOCK_START: f64 = 0.10;
const BLOCK_STEP: f64 = 0.032;
const BLOCK_FALL: f64 = 0.42;
/// Altura de queda, em unidades do cubo.
const DROP: f32 = 6.0;
/// Unidade do cubo, em pixels.
const UNIT: f32 = 44.0;

/// Nome, "by Andreunix" e versão: surgem de 0,25 a 0,70 s, deslizando 16 px da direita.
const SIGN_START: f64 = 0.25;
const SIGN_LEN: f64 = 0.45;
const SLIDE: f32 = 16.0;

/// Barra e linhas de inicialização: de 0,30 a 1,90 s.
const LOAD_START: f64 = 0.30;
const LOAD_LEN: f64 = 1.60;
const BAR_WIDTH: f32 = 320.0;
const LINE_STEP: f32 = 20.0;

/// Brilho diagonal (x + y + z): de 1,45 a 1,95 s.
const SHEEN_START: f64 = 1.45;
const SHEEN_END: f64 = 1.95;

/// Espaço entre o cubo e o texto, e o cartão do logo.
const GAP: f32 = 56.0;
const CARD: f32 = 44.0;

/// Os três blocos cor de âmbar, um por camada, em cantos visíveis: (x, y, z).
const AMBER_CELLS: [(usize, usize, usize); 3] = [(2, 0, 0), (1, 2, 1), (0, 2, 2)];

const COS30: f32 = 0.866_025_4;

/// Arquivo vazio em `%APPDATA%\Andreunix`: quando existe, o som está desligado em todos os apps.
const ARQUIVO_SEM_SOM: &str = "abertura-sem-som";
/// Som da abertura: WAV de 2,9 s embutido no executável.
const SOM: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/abertura/andreunix.wav"));

#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(som: *const std::ffi::c_void, modulo: *mut std::ffi::c_void, sinalizadores: u32) -> i32;
}
const SND_ASYNC: u32 = 0x0001;
const SND_NODEFAULT: u32 = 0x0002;
const SND_MEMORY: u32 = 0x0004;
/// Volume segue "Sons do sistema" no mixer do Windows.
const SND_SYSTEM: u32 = 0x0020_0000;

/// O que cada app informa à abertura. Todo o resto é igual em todos os apps.
pub struct Marca {
    /// Nome do app, em destaque no título (ex.: "CLI Admin V3").
    pub nome: &'static str,
    /// Versão no cartão (ex.: "v3.2.0").
    pub versao: String,
    /// Cor de destaque do app: camada de cima do cubo, "by Andreunix" e barra.
    pub destaque: Color32,
    /// Linhas de inicialização, sempre com fatos reais lidos pelo app.
    pub linhas: Vec<String>,
    /// Fonte do título (Space Grotesk Bold nos apps).
    pub fonte_titulo: FontFamily,
    /// Fonte mono das linhas e da versão.
    pub fonte_mono: FontFamily,
    /// Logo Andreunix como textura, dentro do cartão.
    pub logo: egui::TextureHandle,
}

/// Estado de uma abertura. Crie uma por execução com `nova`; a cada quadro chame `entrada` (em
/// `raw_input_hook`) e `mostrar`.
pub struct Abertura {
    marca: Marca,
    /// `false` quando a chamada não quer som (captura de tela).
    com_som: bool,
    /// Preferência de som: `true` = ligado.
    som_ligado: bool,
    /// Pasta de `abertura-sem-som`. `None` sem `%APPDATA%`: a tecla M então vale só nesta execução.
    pasta: Option<PathBuf>,
    /// Instante fixo de `ANDREUNIX_ABERTURA_QUADRO`, em segundos.
    quadro: Option<f64>,
    /// Início do relógio, marcado no primeiro `mostrar`.
    inicio: Option<Instant>,
    /// Segundos somados ao relógio depois de um clique ou Esc.
    adiantamento: f64,
    /// Pedido de parar o som, atendido no próximo `mostrar`.
    silenciar: bool,
}

impl Abertura {
    /// Prepara a abertura. `com_som = false` a deixa muda (captura de tela). A preferência de som
    /// e `ANDREUNIX_ABERTURA_QUADRO` são lidas aqui.
    pub fn nova(marca: Marca, com_som: bool) -> Self {
        let pasta = pasta_da_preferencia();
        let som_ligado = !pasta.as_deref().is_some_and(sem_som_gravado);
        let quadro = quadro_de(std::env::var("ANDREUNIX_ABERTURA_QUADRO").ok().as_deref());
        Self { marca, com_som, som_ligado, pasta, quadro, inicio: None, adiantamento: 0.0, silenciar: false }
    }

    /// Entrada do app, em `raw_input_hook`. Durante a abertura consome clique, Esc e M antes de o app
    /// vê-los. Antes do primeiro `mostrar` e depois de 2,30 s não consome nada.
    pub fn entrada(&mut self, raw: &mut egui::RawInput) {
        if self.quadro.is_some() {
            return;
        }
        let Some(agora) = self.tempo() else { return };
        if agora >= PULO_ATE {
            return;
        }
        let mut pular = false;
        let mut trocar = false;
        raw.events.retain(|evento| {
            if is_skip_event(evento) {
                pular = true;
                return false;
            }
            if e_tecla_m(evento) {
                trocar |= e_primeira_pressao_de_m(evento);
                return false;
            }
            true
        });
        if trocar {
            self.alterna_som();
        }
        if pular {
            self.adiantamento += PULO_ATE - agora;
            self.silenciar = true;
        }
    }

    /// Desenha a abertura por cima de tudo, em `area`. Devolve `false` quando terminou (e não desenha mais).
    /// Enquanto roda, pede repaint. Com `ANDREUNIX_ABERTURA_QUADRO` devolve sempre `true` e não toca som.
    pub fn mostrar(&mut self, ctx: &egui::Context, area: Rect) -> bool {
        if std::mem::take(&mut self.silenciar) {
            parar_som();
        }
        if let Some(quadro) = self.quadro {
            self.desenha(ctx, area, quadro);
            ctx.request_repaint();
            return true;
        }
        if self.inicio.is_none() {
            self.inicio = Some(Instant::now());
            if self.com_som && self.som_ligado {
                tocar_som();
            }
        }
        let tempo = self.tempo().unwrap_or(0.0);
        if tempo >= DURACAO {
            return false;
        }
        self.desenha(ctx, area, tempo);
        ctx.request_repaint();
        true
    }

    /// `true` quando a abertura está presa num quadro (`ANDREUNIX_ABERTURA_QUADRO`), para captura de tela.
    pub fn quadro_fixo(&self) -> bool {
        self.quadro.is_some()
    }

    /// Segundos desde o primeiro `mostrar`, já com o adiantamento do pulo. `None` antes dele.
    fn tempo(&self) -> Option<f64> {
        self.inicio.map(|inicio| inicio.elapsed().as_secs_f64() + self.adiantamento)
    }

    /// Tecla M: troca a preferência (gravada na pasta, se houver) e pede para parar o som se foi desligado.
    fn alterna_som(&mut self) {
        self.som_ligado = inverte_preferencia(self.som_ligado, self.pasta.as_deref());
        if !self.som_ligado {
            self.silenciar = true;
        }
    }

    /// Um quadro da abertura no instante `tempo`: cobertura, cubo, texto, barra, linhas, dica.
    // `Id::new` é o único id que existe nas duas versões (0.32 e 0.37). Em 0.37 ele está deprecado.
    #[allow(deprecated)]
    fn desenha(&self, ctx: &egui::Context, area: Rect, tempo: f64) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("abertura")));
        let k = content_opacity(tempo);
        let (top, bottom) = (area.top(), area.bottom());

        // Cobertura: colunas FUNDO que escondem o painel. Antes da saída cada uma cobre a altura toda.
        let edges: Vec<f32> = (0..COLUMNS).map(|c| column_edge(c, tempo, top, bottom)).collect();
        for (column, &edge) in edges.iter().enumerate() {
            if edge - top > 0.5 {
                let (x0, x1) = column_span(column, area.left(), area.width());
                painter.rect_filled(Rect::from_min_max(pos2(x0, top), pos2(x1, edge)), 0.0, FUNDO);
            }
        }

        if k > 0.0 {
            self.conteudo(&painter, area, tempo, k);
        }

        // Filete âmbar na borda de baixo de cada coluna que já começou a subir.
        for (column, &edge) in edges.iter().enumerate() {
            if edge < bottom - 0.5 && edge - top > 0.5 {
                let (x0, x1) = column_span(column, area.left(), area.width());
                painter.rect_filled(Rect::from_min_max(pos2(x0, edge - 2.0), pos2(x1, edge)), 0.0, AMBAR);
            }
        }
    }

    /// Conteúdo da abertura, com opacidade `k`. O grupo (cubo + texto) é centralizado pela largura real medida.
    fn conteudo(&self, painter: &Painter, rect: Rect, tempo: f64, k: f32) {
        let marca = &self.marca;
        let titulo = |tamanho: f32| FontId::new(tamanho, marca.fonte_titulo.clone());
        let mono = |tamanho: f32| FontId::new(tamanho, marca.fonte_mono.clone());
        let name_size = medida(painter, marca.nome, titulo(48.0));
        let by_size = medida(painter, "by Andreunix", titulo(20.0));
        let version_size = medida(painter, &marca.versao, mono(13.5));
        let line_width = marca.linhas.iter().map(|linha| medida(painter, linha, mono(13.5)).x).fold(0.0_f32, f32::max);

        let cube_w = 6.0 * COS30 * UNIT;
        let row_h = CARD.max(by_size.y + 2.0 + version_size.y);
        let text_w = [name_size.x, CARD + 12.0 + by_size.x.max(version_size.x), BAR_WIDTH, line_width]
            .into_iter()
            .fold(0.0_f32, f32::max);
        let text_h = name_size.y + 10.0 + row_h + 16.0 + 4.0 + 18.0 + marca.linhas.len() as f32 * LINE_STEP;

        let group_w = cube_w + GAP + text_w;
        let left = rect.center().x - group_w / 2.0;
        let mid_y = rect.center().y;
        let cube_center = pos2(left + cube_w / 2.0, mid_y);
        let text_left = left + cube_w + GAP;
        let text_top = mid_y - text_h / 2.0;

        paint_floor(painter, cube_center, k);
        for index in paint_order() {
            paint_block(painter, index, tempo, k, cube_center, marca.destaque);
        }

        // Nome, cartão com o logo, "by Andreunix" e versão: surgem deslizando da direita.
        let sign = ease_out_cubic((tempo - SIGN_START) / SIGN_LEN);
        let ks = k * sign;
        let slide = SLIDE * (1.0 - sign);
        let name_pos = pos2(text_left + slide, text_top);
        painter.text(name_pos, Align2::LEFT_TOP, marca.nome, titulo(48.0), fade(CREME, ks));
        let row_top = text_top + name_size.y + 10.0;
        let card = Rect::from_min_size(pos2(text_left + slide, row_top), vec2(CARD, CARD));
        painter.rect_filled(card, 8.0, fade(CREME, ks));
        // O PNG tem margem larga; só o miolo entra, para o símbolo ser legível em 44 px.
        painter.image(marca.logo.id(), card.shrink(4.0), Rect::from_min_max(pos2(0.2, 0.2), pos2(0.8, 0.8)), fade(Color32::WHITE, ks));
        let by_pos = pos2(card.right() + 12.0 + slide, row_top);
        painter.text(by_pos, Align2::LEFT_TOP, "by Andreunix", titulo(20.0), fade(marca.destaque, ks));
        painter.text(pos2(by_pos.x, by_pos.y + by_size.y + 2.0), Align2::LEFT_TOP, &marca.versao, mono(13.5), fade(TEXTO_3, ks));

        // Barra e linhas: a barra enche de 0,30 a 1,90 s e cada linha aparece na sua vez.
        let load = ((tempo - LOAD_START) / LOAD_LEN).clamp(0.0, 1.0) as f32;
        let bar = Rect::from_min_size(pos2(text_left, row_top + row_h + 16.0), vec2(BAR_WIDTH, 4.0));
        painter.rect_filled(bar, 2.0, fade(com_alfa(CREME, 30), k));
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * load, bar.height())), 2.0, fade(marca.destaque, k));
        let shown = (load * marca.linhas.len() as f32).ceil() as usize;
        for (index, linha) in marca.linhas.iter().take(shown).enumerate() {
            let pos = pos2(text_left, bar.bottom() + 18.0 + index as f32 * LINE_STEP);
            painter.text(pos, Align2::LEFT_TOP, linha, mono(13.5), fade(TEXTO_2, k));
        }

        // Dica discreta no canto de baixo: M mostra o estado do som, Esc pula.
        let som = if self.som_ligado { "som ligado" } else { "som desligado" };
        let dica = format!("M  {som}      Esc  pular");
        painter.text(rect.right_bottom() - vec2(24.0, 18.0), Align2::RIGHT_BOTTOM, dica, mono(12.0), fade(TEXTO_3, k));
    }
}

/// Pasta da preferência de som: `%APPDATA%\Andreunix`. `None` quando a variável não existe.
fn pasta_da_preferencia() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("Andreunix"))
}

/// Há o arquivo `abertura-sem-som` em `pasta`? Existindo, o som está desligado.
fn sem_som_gravado(pasta: &Path) -> bool {
    pasta.join(ARQUIVO_SEM_SOM).exists()
}

/// Cria (sem som) ou remove (com som) o arquivo vazio em `pasta`. Arquivo já removido não é erro.
fn grava_preferencia(pasta: &Path, sem_som: bool) -> std::io::Result<()> {
    let arquivo = pasta.join(ARQUIVO_SEM_SOM);
    if sem_som {
        fs::create_dir_all(pasta)?;
        fs::File::create(arquivo)?;
        Ok(())
    } else {
        match fs::remove_file(arquivo) {
            Err(erro) if erro.kind() != std::io::ErrorKind::NotFound => Err(erro),
            _ => Ok(()),
        }
    }
}

/// Inverte a preferência de som e grava na pasta, se houver. Devolve o novo estado (`true` = ligado).
/// Se a gravação falhar, a troca vale só nesta execução.
fn inverte_preferencia(ligado: bool, pasta: Option<&Path>) -> bool {
    let novo = !ligado;
    if let Some(pasta) = pasta {
        let _ = grava_preferencia(pasta, !novo);
    }
    novo
}

/// `ANDREUNIX_ABERTURA_QUADRO`: segundos fixos, ou `None` quando ausente, inválido ou negativo.
fn quadro_de(valor: Option<&str>) -> Option<f64> {
    valor?.trim().parse::<f64>().ok().filter(|t| t.is_finite() && *t >= 0.0)
}

/// Tecla M, pelo `Key` ou pelo `Text`: os dois são consumidos para a letra não chegar ao app.
fn e_tecla_m(evento: &egui::Event) -> bool {
    match evento {
        egui::Event::Key { key: egui::Key::M, .. } => true,
        egui::Event::Text(texto) => texto.as_str() == "m" || texto.as_str() == "M",
        _ => false,
    }
}

/// Só a primeira pressão do `Key` M troca a preferência. Repetição automática e soltar não trocam.
fn e_primeira_pressao_de_m(evento: &egui::Event) -> bool {
    matches!(evento, egui::Event::Key { key: egui::Key::M, pressed: true, repeat: false, .. })
}

/// Pose de um bloco em um instante: quanto falta para a posição final e a opacidade.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BlockPose {
    /// Altura acima da posição final, em unidades do cubo (0 quando encaixado).
    drop: f32,
    /// Opacidade de 0 a 1.
    alpha: f32,
}

/// Um clique (qualquer botão pressionado) ou Esc pressionado: são os eventos que pulam a abertura.
fn is_skip_event(event: &egui::Event) -> bool {
    match event {
        egui::Event::PointerButton { pressed: true, .. } => true,
        egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => true,
        _ => false,
    }
}

/// Célula (x, y, z) de cada um dos 27 blocos, cada coordenada de 0 a 2.
/// As camadas caem de baixo para cima: o índice cresce com `z` primeiro.
fn block_cell(index: usize) -> (usize, usize, usize) {
    (index / 3 % 3, index % 3, index / 9)
}

/// Pose do bloco `index` em `time`: cai de `DROP` com saída cúbica e fica opaco ao fim da queda.
fn block_pose(index: usize, time: f64) -> BlockPose {
    let start = BLOCK_START + BLOCK_STEP * index as f64;
    let p = ((time - start) / BLOCK_FALL).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - p).powi(3);
    BlockPose { drop: DROP * (1.0 - eased as f32), alpha: p as f32 }
}

/// Ordem de pintura dos 27 blocos: camada `z` primeiro, depois `x + y`, depois `x`.
/// Cada posição aparece uma única vez, então o desenho segue de trás para a frente.
fn paint_order() -> Vec<usize> {
    let mut order: Vec<usize> = (0..BLOCKS).collect();
    order.sort_by_key(|&index| {
        let (x, y, z) = block_cell(index);
        (z, x + y, x)
    });
    order
}

/// Borda de baixo da coluna `column` da cobertura em `time`: começa em `bottom` e sobe até `top`.
fn column_edge(column: usize, time: f64, top: f32, bottom: f32) -> f32 {
    let start = COVER_START + COVER_STEP * column as f64;
    let p = ((time - start) / COVER_RISE).clamp(0.0, 1.0) as f32;
    top + (1.0 - smoothstep(p)) * (bottom - top)
}

/// Faixa horizontal (x inicial, x final) da coluna `column`. Cada coluna invade 1 px da
/// seguinte, então não sobra fresta entre elas; a última termina exatamente na borda direita.
fn column_span(column: usize, left: f32, width: f32) -> (f32, f32) {
    let step = width / COLUMNS as f32;
    let x0 = left + step * column as f32;
    let x1 = if column + 1 == COLUMNS { left + width } else { x0 + step + 1.0 };
    (x0, x1)
}

/// Multiplicador de opacidade do conteúdo: cheio até 2,30 s e zero em 2,45 s.
fn content_opacity(time: f64) -> f32 {
    (1.0 - (time - FADE_START) / (FADE_END - FADE_START)).clamp(0.0, 1.0) as f32
}

/// Brilho (0 a 1) da onda diagonal sobre um bloco de soma `diagonal` (x + y + z).
/// A onda anda de `-1.5` a `7.5` entre 1,45 s e 1,95 s, então é zero antes e depois.
fn sheen(diagonal: f32, time: f64) -> f32 {
    let s = ((time - SHEEN_START) / (SHEEN_END - SHEEN_START)).clamp(0.0, 1.0) as f32;
    let front = -1.5 + 9.0 * s;
    (1.0 - (diagonal - front).abs() / 1.5).max(0.0)
}

/// Projeção isométrica de um ponto do cubo (coordenadas centradas no cubo) para a tela.
/// `sx = (x - y) * cos(30°) * u`, `sy = (x + y) * 0.5 * u - z * u`.
fn project(x: f32, y: f32, z: f32, center: Pos2) -> Pos2 {
    center + vec2((x - y) * COS30 * UNIT, (x + y) * 0.5 * UNIT - z * UNIT)
}

/// As três faces visíveis de um bloco, cada uma com quatro pontos, na ordem: topo, `+x`, `+y`.
/// Coordenadas do cubo centradas: a célula `c` ocupa `[c - 1.5, c - 0.5]` em cada eixo.
fn block_faces(cell: (usize, usize, usize), drop: f32, center: Pos2) -> [[Pos2; 4]; 3] {
    let x0 = cell.0 as f32 - 1.5;
    let y0 = cell.1 as f32 - 1.5;
    let z0 = cell.2 as f32 - 1.5 + drop;
    let (x1, y1, z1) = (x0 + 1.0, y0 + 1.0, z0 + 1.0);
    let p = |x: f32, y: f32, z: f32| project(x, y, z, center);
    [
        [p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)],
        [p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)],
        [p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1)],
    ]
}

fn smoothstep(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}

fn ease_out_cubic(p: f64) -> f32 {
    (1.0 - (1.0 - p.clamp(0.0, 1.0)).powi(3)) as f32
}

/// Multiplica a opacidade da cor pelo fator `k` (0 a 1).
fn fade(color: Color32, k: f32) -> Color32 {
    let a = (color.a() as f32 * k.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Mesma cor com outra opacidade (0 a 255).
fn com_alfa(color: Color32, alfa: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alfa)
}

/// Escurece a cor até `f` do brilho original (0 a 1).
fn shade(color: Color32, f: f32) -> Color32 {
    let s = |c: u8| (c as f32 * f).round() as u8;
    Color32::from_rgba_unmultiplied(s(color.r()), s(color.g()), s(color.b()), color.a())
}

/// Clareia a cor na direção do branco: 0 mantém, 1 vira branco.
fn lift(color: Color32, f: f32) -> Color32 {
    let s = |c: u8| (c as f32 + (255.0 - c as f32) * f).round() as u8;
    Color32::from_rgba_unmultiplied(s(color.r()), s(color.g()), s(color.b()), color.a())
}

/// Cor de cada bloco: os três de âmbar, a camada de cima na cor de destaque do app e o resto em grafite.
fn block_color(cell: (usize, usize, usize), destaque: Color32) -> Color32 {
    if AMBER_CELLS.contains(&cell) {
        AMBAR
    } else if cell.2 == 2 {
        destaque
    } else {
        LINHA_ALTA
    }
}

/// Largura e altura de um texto já com a fonte escolhida, sem desenhar.
fn medida(painter: &Painter, texto: &str, fonte: FontId) -> Vec2 {
    painter.layout_no_wrap(texto.to_string(), fonte, Color32::WHITE).size()
}

/// Malha isométrica fina sob o cubo, no plano de base (z = -1,5).
fn paint_floor(painter: &Painter, center: Pos2, k: f32) {
    let stroke = Stroke::new(1.0_f32, fade(com_alfa(LINHA, 70), k));
    let floor = -1.5;
    for step in -4..=3 {
        let v = step as f32 + 0.5;
        painter.line_segment([project(v, -3.5, floor, center), project(v, 3.5, floor, center)], stroke);
        painter.line_segment([project(-3.5, v, floor, center), project(3.5, v, floor, center)], stroke);
    }
}

/// Desenha um bloco com as três faces: topo (cor cheia, clareada pela onda), `+x` (70 %) e `+y` (45 %).
fn paint_block(painter: &Painter, index: usize, time: f64, k: f32, center: Pos2, destaque: Color32) {
    let pose = block_pose(index, time);
    let alpha_now = pose.alpha * k;
    if alpha_now <= 0.0 {
        return;
    }
    let cell = block_cell(index);
    let base = block_color(cell, destaque);
    let glow = sheen((cell.0 + cell.1 + cell.2) as f32, time);
    let fills = [lift(base, 0.45 * glow), shade(base, 0.70), shade(base, 0.45)];
    let outline = Stroke::new(1.0_f32, fade(FUNDO, alpha_now));
    for (points, fill) in block_faces(cell, pose.drop, center).into_iter().zip(fills) {
        painter.add(egui::Shape::convex_polygon(points.to_vec(), fade(fill, alpha_now), outline));
    }
}

/// Toca o som da abertura em segundo plano. Falha é ignorada: a abertura segue sem som.
fn tocar_som() {
    // SAFETY: os bytes são `'static` e o toque é assíncrono, então ficam válidos enquanto o Windows toca.
    unsafe { PlaySoundW(SOM.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM) };
}

/// Para o som em curso (tecla M desligando, ou um clique que pulou).
fn parar_som() {
    // SAFETY: PlaySound com ponteiro nulo só interrompe o som que estiver tocando; não lê memória.
    unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Key, Modifiers, PointerButton};
    use std::time::Duration;

    #[test]
    fn blocos_invisiveis_antes_do_inicio() {
        for time in [0.0, 0.05, BLOCK_START] {
            for index in 0..BLOCKS {
                assert_eq!(block_pose(index, time).alpha, 0.0, "bloco {index} em {time}");
            }
        }
    }

    #[test]
    fn todo_bloco_esta_parado_e_opaco_em_1_45() {
        for index in 0..BLOCKS {
            let pose = block_pose(index, 1.45);
            assert_eq!(pose.drop, 0.0, "bloco {index}");
            assert_eq!(pose.alpha, 1.0, "bloco {index}");
        }
    }

    #[test]
    fn doze_colunas_abertas_em_duracao() {
        let (top, bottom) = (0.0, 700.0);
        for column in 0..COLUMNS {
            assert_eq!(column_edge(column, DURACAO, top, bottom), top, "coluna {column}");
            assert_eq!(column_edge(column, COVER_START, top, bottom), bottom, "coluna {column} fechada");
        }
    }

    #[test]
    fn coluna_sobe_de_forma_continua_ate_o_topo() {
        let (top, bottom) = (0.0, 700.0);
        let mut last = bottom;
        for step in 0..=25 {
            let edge = column_edge(0, COVER_START + step as f64 * 0.01, top, bottom);
            assert!(edge <= last, "a borda subiu e desceu em {step}");
            last = edge;
        }
        assert_eq!(last, top);
    }

    #[test]
    fn ordem_de_pintura_tem_27_posicoes_sem_repeticao() {
        let order = paint_order();
        assert_eq!(order.len(), BLOCKS);
        let mut sorted = order.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted, (0..BLOCKS).collect::<Vec<_>>());
    }

    #[test]
    fn ordem_de_pintura_vai_de_baixo_para_cima_e_do_fundo_ao_frente() {
        let keys: Vec<(usize, usize, usize)> = paint_order()
            .into_iter()
            .map(|index| {
                let (x, y, z) = block_cell(index);
                (z, x + y, x)
            })
            .collect();
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn conteudo_some_entre_230_e_245() {
        assert_eq!(content_opacity(2.30), 1.0);
        assert!((content_opacity(2.375) - 0.5).abs() < 1e-6);
        assert_eq!(content_opacity(2.45), 0.0);
        assert_eq!(content_opacity(2.9), 0.0);
    }

    #[test]
    fn colunas_se_emendam_sem_fresta() {
        let (left, width) = (0.0, 1120.0);
        for column in 0..COLUMNS - 1 {
            let (_, end) = column_span(column, left, width);
            let (next_start, _) = column_span(column + 1, left, width);
            assert!(end >= next_start, "fresta entre {column} e {}", column + 1);
        }
        assert_eq!(column_span(COLUMNS - 1, left, width).1, left + width);
        assert_eq!(column_span(0, left, width).0, left);
    }

    #[test]
    fn onda_diagonal_so_existe_entre_145_e_195() {
        for diagonal in 0..=6 {
            assert_eq!(sheen(diagonal as f32, 1.45), 0.0);
            assert_eq!(sheen(diagonal as f32, 1.95), 0.0);
        }
        assert!((0..=6).any(|diagonal| sheen(diagonal as f32, 1.70) > 0.0));
    }

    #[test]
    fn cubo_cabe_em_1120_por_700() {
        let center = pos2(0.0, 0.0);
        let mut points = Vec::new();
        for x in [-1.5, 1.5] {
            for y in [-1.5, 1.5] {
                for z in [-1.5, 1.5] {
                    points.push(project(x, y, z, center));
                }
            }
        }
        let min_x = points.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let max_x = points.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        let min_y = points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let max_y = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let width = max_x - min_x;
        let height = max_y - min_y;
        assert!((width - 6.0 * COS30 * UNIT).abs() < 1e-3, "largura {width}");
        assert!((height - 6.0 * UNIT).abs() < 1e-3, "altura {height}");
        assert!(width < 1120.0 && height < 700.0);
    }

    #[test]
    fn clique_e_esc_pulam_e_outras_teclas_nao() {
        let click = egui::Event::PointerButton {
            pos: pos2(10.0, 10.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let release = egui::Event::PointerButton {
            pos: pos2(10.0, 10.0),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let esc = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let enter = egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert!(is_skip_event(&click));
        assert!(is_skip_event(&esc));
        assert!(!is_skip_event(&release));
        assert!(!is_skip_event(&enter));
        assert!(!is_skip_event(&egui::Event::Text("a".to_string())));
    }

    #[test]
    fn quadro_fixo_aceita_so_tempo_valido() {
        assert_eq!(quadro_de(Some("1.80")), Some(1.80));
        assert_eq!(quadro_de(Some(" 0.5 ")), Some(0.5));
        assert_eq!(quadro_de(Some("0")), Some(0.0));
        for ruim in ["", "abc", "-1", "nan", "inf"] {
            assert_eq!(quadro_de(Some(ruim)), None, "{ruim:?}");
        }
        assert_eq!(quadro_de(None), None);
    }

    #[test]
    fn alternar_grava_e_remove_o_arquivo_numa_pasta_temporaria() {
        let pasta = pasta_temporaria("alterna");
        assert!(!sem_som_gravado(&pasta));
        let ligado = inverte_preferencia(true, Some(pasta.as_path()));
        assert!(!ligado);
        assert!(sem_som_gravado(&pasta));
        assert!(pasta.join(ARQUIVO_SEM_SOM).is_file());
        let ligado = inverte_preferencia(ligado, Some(pasta.as_path()));
        assert!(ligado);
        assert!(!sem_som_gravado(&pasta));
        let _ = fs::remove_dir_all(&pasta);
    }

    #[test]
    fn m_alterna_o_som_e_so_a_primeira_pressao_conta() {
        let mut abertura = abertura_de_teste(Some(Instant::now()), None);
        let sobra = entrada_com(&mut abertura, vec![tecla(Key::M, true, false), egui::Event::Text("m".to_string())]);
        assert!(sobra.is_empty());
        assert!(!abertura.som_ligado);
        assert!(abertura.silenciar, "desligar pede para parar o som na hora");
        abertura.silenciar = false;

        // Repetição automática, soltar e a letra maiúscula são consumidos, mas não trocam nada.
        let sobra = entrada_com(
            &mut abertura,
            vec![tecla(Key::M, true, true), tecla(Key::M, false, false), egui::Event::Text("M".to_string())],
        );
        assert!(sobra.is_empty());
        assert!(!abertura.som_ligado);
        assert!(!abertura.silenciar);

        // Ligar não para nada: vale a partir da próxima abertura.
        let sobra = entrada_com(&mut abertura, vec![tecla(Key::M, true, false)]);
        assert!(sobra.is_empty());
        assert!(abertura.som_ligado);
        assert!(!abertura.silenciar);
    }

    #[test]
    fn teclas_e_textos_que_nao_sao_da_abertura_passam_para_o_app() {
        let mut abertura = abertura_de_teste(Some(Instant::now()), None);
        let sobra = entrada_com(&mut abertura, vec![tecla(Key::Enter, true, false), egui::Event::Text("n".to_string())]);
        assert_eq!(sobra.len(), 2);
        assert!(abertura.som_ligado);
    }

    #[test]
    fn antes_do_primeiro_mostrar_a_entrada_nao_consome_nada() {
        let mut abertura = abertura_de_teste(None, None);
        let sobra = entrada_com(&mut abertura, vec![clique(), tecla(Key::Escape, true, false), tecla(Key::M, true, false)]);
        assert_eq!(sobra.len(), 3);
        assert!(abertura.som_ligado);
        assert_eq!(abertura.adiantamento, 0.0);
    }

    #[test]
    fn esc_e_clique_pulam_para_230_e_pedem_para_parar_o_som() {
        let mut abertura = abertura_de_teste(Some(Instant::now() - Duration::from_secs(1)), None);
        let sobra = entrada_com(&mut abertura, vec![tecla(Key::Escape, true, false)]);
        assert!(sobra.is_empty());
        assert!(abertura.silenciar);
        let tempo = abertura.tempo().unwrap();
        assert!((tempo - PULO_ATE).abs() < 0.01, "tempo {tempo}");

        let mut abertura = abertura_de_teste(Some(Instant::now() - Duration::from_secs(1)), None);
        let sobra = entrada_com(&mut abertura, vec![clique()]);
        assert!(sobra.is_empty());
        assert!((abertura.tempo().unwrap() - PULO_ATE).abs() < 0.01);
    }

    #[test]
    fn depois_de_230_a_entrada_nao_consome_nada() {
        let mut abertura = abertura_de_teste(Some(Instant::now() - Duration::from_millis(2500)), None);
        let sobra = entrada_com(&mut abertura, vec![clique(), tecla(Key::Escape, true, false), tecla(Key::M, true, false)]);
        assert_eq!(sobra.len(), 3);
        assert_eq!(abertura.adiantamento, 0.0);
        assert!(abertura.som_ligado);
    }

    #[test]
    fn quadro_fixo_nao_consome_entrada_e_fica_preso() {
        let mut abertura = abertura_de_teste(Some(Instant::now()), Some(1.80));
        let sobra = entrada_com(&mut abertura, vec![clique(), tecla(Key::M, true, false)]);
        assert_eq!(sobra.len(), 2);
        assert_eq!(abertura.adiantamento, 0.0);
        assert!(abertura.som_ligado);
        assert!(abertura.quadro_fixo());
    }

    /// Pasta temporária própria de cada teste. Nunca é `%APPDATA%`.
    fn pasta_temporaria(nome: &str) -> PathBuf {
        let pasta = std::env::temp_dir().join(format!("andreunix-abertura-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&pasta);
        pasta
    }

    /// Abertura montada à mão: não lê o ambiente, não toca som e não grava preferência.
    fn abertura_de_teste(inicio: Option<Instant>, quadro: Option<f64>) -> Abertura {
        let ctx = egui::Context::default();
        let logo = ctx.load_texture("teste", egui::ColorImage::filled([1, 1], Color32::WHITE), egui::TextureOptions::LINEAR);
        Abertura {
            marca: Marca {
                nome: "Teste",
                versao: "v0.0.0".to_string(),
                destaque: Color32::WHITE,
                linhas: Vec::new(),
                fonte_titulo: FontFamily::Proportional,
                fonte_mono: FontFamily::Monospace,
                logo,
            },
            com_som: true,
            som_ligado: true,
            pasta: None,
            quadro,
            inicio,
            adiantamento: 0.0,
            silenciar: false,
        }
    }

    fn tecla(key: Key, pressed: bool, repeat: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
    }

    fn clique() -> egui::Event {
        egui::Event::PointerButton {
            pos: pos2(10.0, 10.0),
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }
    }

    /// Passa os eventos por `entrada` e devolve os que sobraram para o app.
    fn entrada_com(abertura: &mut Abertura, events: Vec<egui::Event>) -> Vec<egui::Event> {
        let mut raw = egui::RawInput { events, ..Default::default() };
        abertura.entrada(&mut raw);
        raw.events
    }
}
