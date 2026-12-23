//! Native input-method bridge. Ranges from GPUI are UTF-16; Rust slicing is always at a
//! scalar boundary. Sensitive fields expose mask glyphs, not their contents, to IMEs.
use super::*;
use gpui::{Bounds, ClipboardItem, EntityInputHandler, Pixels, Point, UTF16Selection};
use std::ops::Range;
fn offset(text: &str, index: usize) -> usize {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 + ch.len_utf16() > index {
            return byte;
        }
        utf16 += ch.len_utf16()
    }
    text.len()
}
pub(super) fn normalized(text: &str, range: Range<usize>) -> (Range<usize>, Range<usize>) {
    let a = offset(text, range.start.min(range.end));
    let b = offset(text, range.start.max(range.end));
    (
        a..b,
        text[..a].encode_utf16().count()..text[..b].encode_utf16().count(),
    )
}
impl Fields {
    pub(super) fn focus_on(&mut self, field: Field) {
        let n = self.get(field).encode_utf16().count();
        self.focus = Some(field);
        self.pending_focus.set(true);
        self.reversed = false;
        *self.layout.borrow_mut() = None;
        self.area.reset();
        self.selection = n..n;
        self.marked = None
    }
    pub(super) fn protected(f: Field) -> bool {
        matches!(
            f,
            Field::Password
                | Field::MetadataKey
                | Field::Pin
                | Field::UsenetSecret
                | Field::SettingSecret
                | Field::ServerPassword
                | Field::ServerUsername
        )
    }
    pub(super) fn pointer(&mut self, field: Field, index: usize, extend: bool) {
        let target = normalized(self.get(field), index..index).1.start;
        let anchor = if !extend {
            target
        } else if self.reversed {
            self.selection.end
        } else {
            self.selection.start
        };
        self.reversed = target < anchor;
        self.selection = anchor.min(target)..anchor.max(target);
        self.marked = None;
    }
    fn edit(
        &mut self,
        field: Field,
        range: Option<Range<usize>>,
        insert: &str,
        marked: Option<Option<Range<usize>>>,
    ) {
        if insert.chars().any(|ch| ch.is_control()) {
            return;
        }
        self.put(field, range, insert, marked)
    }
    /// The same with any letters: a text of several lines has their ends in it too.
    fn put(
        &mut self,
        field: Field,
        range: Option<Range<usize>>,
        insert: &str,
        marked: Option<Option<Range<usize>>>,
    ) {
        let current = self.get(field);
        let range = range
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection.clone());
        let (bytes, units) = normalized(current, range);
        if current.len() - bytes.len() + insert.len() > 4096 {
            return;
        }
        if field == Field::PlaybackPartyMessage
            && current[..bytes.start].chars().count()
                + current[bytes.end..].chars().count()
                + insert.chars().count()
                > nuvio_party::PARTY_CHAT_MAX_LENGTH
        {
            return;
        }
        let auth_changed = matches!(field, Field::Email | Field::Password)
            && &current[bytes.clone()] != insert;
        self.get_mut(field).replace_range(bytes, insert);
        self.auth_edit_epoch.note_replacement(field, auth_changed);
        let start = units.start;
        let end = start + insert.encode_utf16().count();
        self.marked = marked.as_ref().and_then(|_| (end > start).then_some(start..end));
        self.reversed = false;
        self.selection = match marked.flatten() {
            Some(sel) => {
                let (_, r) = normalized(insert, sel);
                start + r.start..start + r.end
            }
            None => end..end,
        };
    }
    pub(super) fn command(
        &mut self,
        field: Field,
        key: &str,
        shift: bool,
        ctrl: bool,
        cx: &mut Context<Player>,
    ) -> bool {
        let s = self.get(field);
        let (bytes, units) = normalized(s, self.selection.clone());
        let end = s.encode_utf16().count();
        if ctrl {
            match key {
                "a" => {
                    self.selection = 0..end;
                    self.reversed = false;
                }
                "v" => {
                    if let Some(value) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        if field == Field::SettingArea {
                            let value = value.replace("\r\n", "\n").replace(['\r', '\t'], " ");
                            self.put(field, None, &value, None);
                            return true;
                        }
                        self.edit(field, None, value.trim_end_matches(['\n', '\r']), None)
                    }
                }
                "c" | "x" => {
                    if !Self::protected(field) && !bytes.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(s[bytes].into()));
                        if key == "x" {
                            self.edit(field, None, "", None)
                        }
                    }
                }
                _ => return false,
            }
            return true;
        }
        let before = s[..bytes.start].chars().next_back().map_or(0, char::len_utf16);
        let after = s[bytes.end..].chars().next().map_or(0, char::len_utf16);
        match key {
            "enter" if field == Field::SettingArea => self.put(field, None, "\n", None),
            "up" | "down" if field == Field::SettingArea => {
                let caret = if self.reversed { units.start } else { units.end };
                let lines = self.layout.borrow().clone();
                let target = lines.and_then(|lines| lines.beside(field, caret, key == "up"));
                self.pointer(field, target.unwrap_or(caret), shift);
            }
            "home" | "end" if field == Field::SettingArea => {
                let caret = offset(s, if self.reversed { units.start } else { units.end });
                let line = if key == "home" {
                    s[..caret].rfind('\n').map_or(0, |at| at + 1)
                } else {
                    s[caret..].find('\n').map_or(s.len(), |at| caret + at)
                };
                let target = s[..line].encode_utf16().count();
                self.pointer(field, target, shift);
            }
            "backspace" | "delete" => {
                let range = if !units.is_empty() {
                    units
                } else if key == "backspace" {
                    units.start.saturating_sub(before)..units.start
                } else {
                    units.end..units.end + after
                };
                self.edit(field, Some(range), "", None)
            }
            "left" | "right" | "home" | "end" => {
                let caret = if self.reversed { units.start } else { units.end };
                let raw = offset(s, caret);
                let target = match key {
                    "home" => 0,
                    "end" => end,
                    "left" if !shift && !units.is_empty() => units.start,
                    "right" if !shift && !units.is_empty() => units.end,
                    "left" => caret.saturating_sub(s[..raw].chars().next_back().map_or(0, char::len_utf16)),
                    _ => caret + s[raw..].chars().next().map_or(0, char::len_utf16),
                };
                self.pointer(field, target, shift);
            }
            _ => return false,
        }
        true
    }
}
impl EntityInputHandler for Player {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        adj: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let f = &self.desktop.as_ref()?.fields;
        let field = f.focus?;
        let s = f.get(field);
        let (b, units) = normalized(s, r);
        *adj = Some(units.clone());
        Some(if Fields::protected(field) {
            "•".repeat(units.len())
        } else {
            s[b].into()
        })
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let f = &self.desktop.as_ref()?.fields;
        let field = f.focus?;
        Some(UTF16Selection {
            range: normalized(f.get(field), f.selection.clone()).1,
            reversed: f.reversed,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.desktop.as_ref()?.fields.marked.clone()
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = self.desktop.as_mut() {
            let committed = a.fields.marked.take().is_some();
            let field = a.fields.focus;
            if let Some(field) = field.filter(|_| committed) {
                self.text_edited(field, cx);
            }
            cx.notify();
        }
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(a) = self.desktop.as_mut()
            && let Some(f) = a.fields.focus
        {
            let previous_auth_epoch = a.fields.auth_edit_epoch.snapshot();
            a.fields.edit(f, r, s, None);
            a.clear_auth_error_after_edit(previous_auth_epoch);
            self.text_edited(f, cx);
            cx.notify()
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        sel: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(a) = self.desktop.as_mut()
            && let Some(f) = a.fields.focus
        {
            let previous_auth_epoch = a.fields.auth_edit_epoch.snapshot();
            a.fields.edit(f, r, s, Some(sel));
            a.clear_auth_error_after_edit(previous_auth_epoch);
            cx.notify()
        }
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let fields = &self.desktop.as_ref()?.fields;
        // Asked only by the system, to place its candidate list, so in the display's own pixels.
        let scale = crate::ui_scale::current();
        let bounds = fields.layout.borrow().as_ref()?.range(fields.focus?, r)?;
        Some(bounds.map(|length| length * scale))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let fields = &self.desktop.as_ref()?.fields;
        let p = p / crate::ui_scale::current();
        fields.layout.borrow().as_ref()?.index(fields.focus?, p)
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(a) = self.desktop.as_mut()
            && let Some(f) = a.fields.focus
        {
            a.fields.reversed = false;
            a.fields.selection = normalized(a.fields.get(f), r).1;
            cx.notify()
        }
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let f = &self.desktop.as_ref()?.fields;
        Some(f.get(f.focus?).encode_utf16().count())
    }
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.commands.is_none() && self.desktop.as_ref().is_some_and(|a| a.fields.focus.is_some())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_replacement_and_marked_text_are_scalar_safe() {
        let mut f = Fields {
            search: "A🦉Z".into(),
            ..Fields::default()
        };
        f.focus_on(Field::Search);
        f.edit(Field::Search, Some(1..3), "あ", Some(Some(1..1)));
        assert_eq!(f.search, "AあZ");
        assert_eq!(f.marked, Some(1..2));
        f.edit(Field::Search, None, "日本", None);
        assert_eq!(f.search, "A日本Z");
        assert_eq!(f.selection, 3..3);
        f.edit(Field::Search, None, "\n", None);
        assert_eq!(f.search, "A日本Z");
        assert_eq!(normalized("🦉a", 1..2), (0..4, 0..2));
        f.focus_on(Field::SettingArea);
        f.put(Field::SettingArea, None, "a\nb", None);
        assert_eq!((f.setting_value.as_str(), f.selection.clone()), ("a\nb", 3..3));
    }
}
