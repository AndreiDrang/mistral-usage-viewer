use std::ops::Range;

use gpui::{
    actions, blue, div, fill, hsla, point, prelude::*, px, relative, rgb, size, App, Bounds,
    ClipboardItem, Context, CursorStyle, Element, ElementInputHandler, Entity, EntityInputHandler,
    FocusHandle, Focusable, GlobalElementId, LayoutId, MouseButton, MouseDownEvent, PaintQuad,
    Pixels, ShapedLine, SharedString, TextRun, UTF16Selection, Window,
};

actions!(
    text_input,
    [Backspace, Delete, Left, Right, Home, End, SelectAll, Paste, Copy, Cut,]
);

pub type TextInputEntity = Entity<TextInput>;

pub struct TextInput {
    value: String,
    placeholder: SharedString,
    masked: bool,
    focus_handle: FocusHandle,
    cursor: usize,
    selection: Option<Range<usize>>,
}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>, masked: bool) -> Self {
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            masked,
            focus_handle: cx.focus_handle(),
            cursor: 0,
            selection: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.value
    }

    pub fn set_text(
        &mut self,
        value: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.value = value.into();
        self.cursor = self.value.len();
        self.selection = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn on_mouse_down(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();
        self.cursor = self.value.len();
        self.selection = None;
        cx.notify();
    }

    fn left(&mut self, _: &Left, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = previous_boundary(&self.value, self.cursor);
        self.selection = None;
        cx.notify();
    }

    fn right(&mut self, _: &Right, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = next_boundary(&self.value, self.cursor);
        self.selection = None;
        cx.notify();
    }

    fn home(&mut self, _: &Home, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = 0;
        self.selection = None;
        cx.notify();
    }

    fn end(&mut self, _: &End, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = self.value.len();
        self.selection = None;
        cx.notify();
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.cursor = self.value.len();
        self.selection = Some(0..self.value.len());
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection.clone().unwrap_or_else(|| {
            let start = previous_boundary(&self.value, self.cursor);
            start..self.cursor
        });
        self.replace_bytes(range, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection.clone().unwrap_or_else(|| {
            let end = next_boundary(&self.value, self.cursor);
            self.cursor..end
        });
        self.replace_bytes(range, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_selection(&text.replace('\n', " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.masked {
            return;
        }
        if let Some(range) = self.selection.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.value[range].to_owned()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.masked {
            return;
        }
        if let Some(range) = self.selection.clone() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.value[range.clone()].to_owned(),
            ));
            self.replace_bytes(range, "", window, cx);
        }
    }

    fn replace_selection(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection.clone().unwrap_or(self.cursor..self.cursor);
        self.replace_bytes(range, text, window, cx);
    }

    fn replace_bytes(
        &mut self,
        range: Range<usize>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = normalized_range(&self.value, range);
        let mut value = self.value[..range.start].to_owned();
        value.push_str(text);
        value.push_str(&self.value[range.end..]);
        self.cursor = range.start + text.len();
        self.value = value;
        self.selection = None;
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = normalized_range(&self.value, range_from_utf16(&self.value, range_utf16));
        actual_range.replace(range_to_utf16(&self.value, range.clone()));
        Some(self.value[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.selection.clone().unwrap_or(self.cursor..self.cursor);
        Some(UTF16Selection {
            range: range_to_utf16(&self.value, range),
            reversed: false,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = normalized_range(&self.value, range_from_utf16(&self.value, range_utf16));
        self.cursor = range.end;
        self.selection = (range.start != range.end).then_some(range);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .map(|range| range_from_utf16(&self.value, range))
            .unwrap_or_else(|| self.selection.clone().unwrap_or(self.cursor..self.cursor));
        self.replace_bytes(range, text, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_text_in_range(range_utf16, new_text, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        None
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.value.encode_utf16().count())
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus_handle = self.focus_handle.clone();
        div()
            .id(("text-input", cx.entity().entity_id()))
            .key_context("TextInput")
            .track_focus(&focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .w_full()
            .h(px(36.))
            .px(px(8.))
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(rgb(0xcbd5e1))
            .rounded(px(6.))
            .child(TextInputElement { input: cx.entity() })
    }
}

struct TextInputElement {
    input: Entity<TextInput>,
}

struct TextInputPrepaint {
    line: ShapedLine,
    cursor: Option<PaintQuad>,
}

impl Element for TextInputElement {
    type RequestLayoutState = ();
    type PrepaintState = TextInputPrepaint;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = gpui::Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let is_focused = input.focus_handle.is_focused(window);
        let display_text: SharedString = if input.value.is_empty() {
            input.placeholder.clone()
        } else if input.masked {
            "•".repeat(input.value.chars().count()).into()
        } else {
            input.value.clone().into()
        };
        let display_cursor = if input.value.is_empty() {
            0
        } else if input.masked {
            input.value[..input.cursor].chars().count() * "•".len()
        } else {
            input.cursor.min(display_text.len())
        };
        let style = window.text_style();
        let color = if input.value.is_empty() {
            hsla(0., 0., 0.58, 1.)
        } else {
            style.color
        };
        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &[run], None);
        let cursor = is_focused.then(|| {
            let x = line.x_for_index(display_cursor.min(line.len()));
            fill(
                Bounds::new(
                    point(bounds.left() + x, bounds.top()),
                    size(px(1.5), window.line_height()),
                ),
                blue(),
            )
        });
        TextInputPrepaint { line, cursor }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        prepaint
            .line
            .paint(
                bounds.origin,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            )
            .unwrap();
        if let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }
    }
}

fn previous_boundary(content: &str, offset: usize) -> usize {
    content
        .char_indices()
        .rev()
        .find_map(|(index, _)| (index < offset).then_some(index))
        .unwrap_or(0)
}

fn next_boundary(content: &str, offset: usize) -> usize {
    content
        .char_indices()
        .find_map(|(index, _)| (index > offset).then_some(index))
        .unwrap_or(content.len())
}

fn normalized_range(content: &str, range: Range<usize>) -> Range<usize> {
    let start = range.start.min(content.len());
    let end = range.end.min(content.len()).max(start);
    let mut normalized_start = start;
    while normalized_start > 0 && !content.is_char_boundary(normalized_start) {
        normalized_start -= 1;
    }
    let mut normalized_end = end;
    while normalized_end > normalized_start && !content.is_char_boundary(normalized_end) {
        normalized_end -= 1;
    }
    normalized_start..normalized_end
}

fn offset_from_utf16(content: &str, offset: usize) -> usize {
    let mut utf8_offset = 0;
    let mut utf16_count = 0;
    for ch in content.chars() {
        if utf16_count >= offset {
            break;
        }
        utf16_count += ch.len_utf16();
        utf8_offset += ch.len_utf8();
    }
    utf8_offset
}

fn offset_to_utf16(content: &str, offset: usize) -> usize {
    content[..offset.min(content.len())].encode_utf16().count()
}

fn range_from_utf16(content: &str, range: Range<usize>) -> Range<usize> {
    offset_from_utf16(content, range.start)..offset_from_utf16(content, range.end)
}

fn range_to_utf16(content: &str, range: Range<usize>) -> Range<usize> {
    offset_to_utf16(content, range.start)..offset_to_utf16(content, range.end)
}
