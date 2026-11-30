//! Detalhes: um texto (Markdown) guardado no próprio objeto, que não aparece
//! no desenho. Uma aba dobrada cor de nota no canto de cima à direita avisa
//! que o objeto tem detalhes.
//!
//! No arquivo o texto fica em `customData.rustdrawDetails`; o Excalidraw
//! guarda e devolve o campo sem mostrar nada.

use crate::geom;
use crate::icons;
use crate::label;
use crate::model::Element;
use crate::render::Cam;
use egui::{Color32, Painter, Pos2, Rect, vec2};
use serde_json::{Map, Value, json};

const KEY: &str = "rustdrawDetails";
/// Lado da aba, em px de tela (o mesmo em qualquer zoom).
pub const TAB: f32 = 24.0;
/// Quanto a aba sai do canto do objeto, em x e em y.
const OUT: f32 = 6.0;

// Desenho da aba, na grade de 24 px (design "Detalhes nos objetos").
const BODY: &str = "M1.4 1.8 C8 1.4 16 1.6 22.6 1.3 L22.7 16.8 L16.8 22.7 \
                    C11 22.9 6 22.5 1.5 22.7 C1.2 16 1.6 8 1.4 1.8 Z";
const FOLD: &str = "M16.8 22.7 L17.3 17.3 L22.7 16.8 Z";
const LINES: &str = "M5 7.6 C6.2 6.4 7.4 6.4 8.6 7.6 C9.8 8.8 11 8.8 12.2 7.6 \
                     C13.2 6.6 14.4 6.6 15.6 7.4 M5.2 11.8 H14.8 M5.2 15.8 H10.8";

/// Os detalhes de `e`, se houver algo escrito.
pub fn get(e: &Element) -> Option<&str> {
    e.extra
        .get("customData")
        .and_then(|d| d.get(KEY))
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
}

/// Todo objeto pode ter detalhes, menos o texto que é rótulo de outra forma
/// (os detalhes vão na forma).
pub fn can_have(e: &Element) -> bool {
    !e.is_deleted && label::container_id(e).is_none()
}

/// O texto guardado, como foi escrito (mesmo que só tenha espaços).
pub fn raw(e: &Element) -> &str {
    e.extra
        .get("customData")
        .and_then(|d| d.get(KEY))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// Escreve os detalhes de `e`; texto vazio apaga. Os outros campos de
/// `customData` ficam como estavam. Diz se mudou algo.
pub fn set(e: &mut Element, text: &str) -> bool {
    let keep = !text.is_empty();
    let old = e.extra.get("customData").and_then(|d| d.get(KEY));
    if keep && old.and_then(Value::as_str) == Some(text) || !keep && old.is_none() {
        return false;
    }
    let mut data = match e.extra.remove("customData") {
        Some(Value::Object(m)) => m,
        // um customData que não é objeto: só some se for para escrever
        Some(other) if !keep => {
            e.set_field("customData", other);
            return false;
        }
        _ => Map::new(),
    };
    if keep {
        data.insert(KEY.into(), json!(text));
    } else {
        data.remove(KEY);
    }
    if !data.is_empty() {
        e.set_field("customData", Value::Object(data));
    }
    true
}

/// Canto do objeto onde a aba se prende: o canto da caixa (já girada) mais
/// para cima e para a direita; em linhas, setas e desenho livre, o canto
/// de cima à direita da caixa envolvente.
fn anchor(e: &Element) -> geom::P {
    if e.has_points() {
        let b = geom::aabb(e);
        return geom::P::new(b.max.x, b.min.y);
    }
    geom::corners(e)
        .into_iter()
        .max_by(|a, b| (a.x - a.y).total_cmp(&(b.x - b.y)))
        .unwrap()
}

/// Onde fica a aba de `e` na tela: no canto de cima à direita do objeto,
/// saindo `OUT` px para fora.
pub fn tab_rect(e: &Element, cam: &Cam) -> Rect {
    let corner = cam.s(anchor(e));
    Rect::from_min_size(
        Pos2::new(corner.x + OUT - TAB, corner.y - OUT),
        vec2(TAB, TAB),
    )
}

/// O objeto (índice) cuja aba está sob o ponto `screen`; a de cima ganha.
pub fn tab_at(els: &[Element], cam: &Cam, screen: Pos2) -> Option<usize> {
    els.iter()
        .enumerate()
        .rev()
        .find(|(_, e)| can_have(e) && get(e).is_some() && tab_rect(e, cam).contains(screen))
        .map(|(i, _)| i)
}

/// Pinta a aba no quadrado `r` da tela. `hover` levanta a sombra.
pub fn paint_tab(p: &Painter, r: Rect, dark: bool, hover: bool) {
    let (body, fold) = if dark {
        (
            Color32::from_rgb(0xe9, 0xd6, 0x86),
            Color32::from_rgb(0xcd, 0xb4, 0x54),
        )
    } else {
        (
            Color32::from_rgb(0xff, 0xec, 0x99),
            Color32::from_rgb(0xf2, 0xd0, 0x6b),
        )
    };
    // sombra (0,1) blur 2 a 25%; ao passar o mouse, (0,2) blur 6
    let (dy, blur) = if hover { (2.0, 6.0) } else { (1.0, 2.0) };
    const LAYERS: usize = 4;
    let alpha = 1.0 - (1.0f32 - 0.25).powf(1.0 / LAYERS as f32);
    let shade = Color32::from_rgba_unmultiplied(32, 28, 25, (alpha * 255.0).round() as u8);
    for i in 0..LAYERS {
        let d = blur * ((i as f32 + 0.5) / LAYERS as f32 - 0.5);
        let s = r.translate(vec2(0.0, dy)).expand(d);
        icons::fill_path(p, s, BODY, shade);
    }
    icons::fill_path(p, r, BODY, body);
    icons::fill_path(p, r, FOLD, fold);
    icons::stroke_path(
        p,
        r,
        LINES,
        1.4,
        Color32::from_rgba_unmultiplied(0x1e, 0x1e, 0x1e, 128),
    );
}

/// O texto dos detalhes para uma dica curta: no máximo `lines` linhas.
pub fn preview(text: &str, lines: usize) -> String {
    let mut out: Vec<&str> = text.lines().take(lines).collect();
    if text.lines().count() > lines {
        out.push("…");
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Style;

    fn rect() -> Element {
        Element::new("rectangle", 100.0, 50.0, &Style::default())
    }

    #[test]
    fn details_live_in_custom_data_next_to_other_fields() {
        let mut r = rect();
        r.set_field("customData", json!({"rustdrawNote": true}));
        assert!(set(&mut r, "## API\n- timeout 5 s"));
        assert_eq!(get(&r), Some("## API\n- timeout 5 s"));
        assert_eq!(r.extra["customData"]["rustdrawNote"], true);
        assert!(!set(&mut r, "## API\n- timeout 5 s"));
        // só espaços não conta como detalhe (sem aba), mas fica guardado
        assert!(set(&mut r, "  \n"));
        assert_eq!(get(&r), None);
        assert_eq!(raw(&r), "  \n");
        // apagar deixa o resto
        assert!(set(&mut r, ""));
        assert_eq!(get(&r), None);
        assert_eq!(r.extra["customData"], json!({"rustdrawNote": true}));
    }

    #[test]
    fn erasing_the_only_field_drops_custom_data() {
        let mut r = rect();
        assert!(!set(&mut r, ""));
        assert!(r.extra.get("customData").is_none());
        set(&mut r, "oi");
        set(&mut r, "");
        assert!(r.extra.get("customData").is_none());
    }

    #[test]
    fn a_label_has_no_details_of_its_own() {
        let mut t = Element::new("text", 0.0, 0.0, &Style::default());
        assert!(can_have(&t));
        t.set_field("containerId", json!("caixa"));
        assert!(!can_have(&t));
    }

    #[test]
    fn the_tab_sits_on_the_top_right_corner_at_any_zoom() {
        let mut r = rect();
        r.width = 200.0;
        r.height = 80.0;
        set(&mut r, "x");
        for zoom in [0.5, 1.0, 3.0] {
            let cam = Cam {
                scroll: geom::P::new(10.0, -20.0),
                zoom,
                origin: Pos2::new(5.0, 7.0),
            };
            let t = tab_rect(&r, &cam);
            let corner = cam.s(geom::P::new(300.0, 50.0));
            assert_eq!(t.size(), vec2(TAB, TAB));
            assert_eq!(t.right_top(), corner + vec2(OUT, -OUT));
            let els = [r.clone()];
            assert_eq!(tab_at(&els, &cam, t.center()), Some(0));
            assert_eq!(tab_at(&els, &cam, t.left_top() - vec2(2.0, 0.0)), None);
        }
    }

    #[test]
    fn a_turned_shape_keeps_the_tab_on_its_own_corner() {
        let mut r = rect();
        r.width = 200.0;
        r.height = 80.0;
        let cam = Cam {
            scroll: geom::P::new(0.0, 0.0),
            zoom: 1.0,
            origin: Pos2::ZERO,
        };
        // girado 180°: o canto "ne" foi para baixo à esquerda; vale o que
        // está em cima à direita na tela
        r.angle = std::f64::consts::PI;
        let t = tab_rect(&r, &cam);
        assert!((t.right_top() - Pos2::new(306.0, 44.0)).length() < 0.01);
        // girado um pouco: a aba vai com o canto, não com a caixa envolvente
        r.angle = 0.3;
        let ne = geom::corners(&r)[1];
        let t = tab_rect(&r, &cam);
        assert!((t.right_top() - Pos2::new(ne.x + OUT, ne.y - OUT)).length() < 0.01);
    }

    #[test]
    fn preview_cuts_long_text() {
        assert_eq!(preview("a\nb", 3), "a\nb");
        assert_eq!(preview("a\nb\nc\nd", 2), "a\nb\n…");
    }
}
