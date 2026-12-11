//! The character a finger's long press on `El::selectable` text takes: the one whose drawn
//! glyph box holds the point, as touch browsers pick the word under the finger rather than the
//! one beside the nearest caret. Blank space, whitespace and an ellipsis take nothing.
use super::*;

impl RuntimeCore {
    /// Byte offset of the character of node `i`'s text drawn under window point (x, y): `None`
    /// off its glyphs (past a line's end, between paragraphs), on whitespace (a newline's
    /// highlight strip, a narrow no-break space) or on an elision's ellipsis.
    pub(in crate::runtime) fn text_char_at(&self, i: usize, x: f32, y: f32) -> Option<usize> {
        let n = &self.tree.nodes[i];
        let spec = n.text()?;
        let z = self.paint.drawn_scale.get(i).copied().unwrap_or(1.0).max(1e-4);
        let (rect, x, y) = self.unturned_box_and_point(i, x, y);
        let ins = self.tree.tables.node_inset(n);
        if let Some(pt) = spec.positioned() {
            let tf = super::positioned::PositionedTransform::from_window_box(ins, pt, rect, z);
            let [sx, sy] = tf.to_source(x, y)?;
            let at = pt.hit(sx, sy).1?;
            let ch = pt.text().get(at..)?.chars().next()?;
            let covered = pt.range_boxes(at, at + ch.len_utf8()).iter()
                .any(|r| (r[0]..=r[0] + r[2]).contains(&sx) && (r[1]..=r[1] + r[3]).contains(&sy));
            return (covered && !ch.is_whitespace()).then_some(at);
        }
        let flow = n.text_layout()?.view();
        let s = self.env.scale;
        let [ox, oy] = links::origin(ins, spec, flow, rect, s, z);
        let (fx, fy) = ((x - ox) * s / z, (y - oy) * s / z);
        let hit = flow.hit(fx, fy);
        let content = self.content_of(i);
        let on_ellipsis = |drawn: usize| n.elided.is_some_and(|e| (e.head..e.after()).contains(&drawn));
        let (at, ch) = [hit.before, Some(hit.index)].into_iter().flatten().filter(|&d| !on_ellipsis(d)).find_map(|drawn| {
            let at = n.elided.map_or(drawn, |e| e.content(drawn));
            let ch = content.get(at..)?.chars().next()?;
            let (a, b) = n.elided.map_or((at, at + ch.len_utf8()), |e| e.range(at, at + ch.len_utf8()));
            flow.range_boxes(a, b, true).iter().any(|(bb, _)| {
                (bb.x0 as f32..=bb.x1 as f32).contains(&fx) && (bb.y0 as f32..=bb.y1 as f32).contains(&fy)
            }).then_some((at, ch))
        })?;
        (!ch.is_whitespace()).then_some(at)
    }
}
