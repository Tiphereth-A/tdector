//! Shared UI builders. Control requests are consumed only by the widget they address.
use crate::ui::states::state::DecryptionApp;
#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
use crate::{
    control::lifecycle::{WindowGeometry, WindowRegistry},
    ui::popups::coordinator::Tool,
};
use eframe::egui;
#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
use std::{cell::RefCell, rc::Rc};

#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
#[derive(Clone)]
struct Scope {
    registry: Rc<RefCell<WindowRegistry>>,
    handle: String,
}
#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
thread_local! { static SCOPES: RefCell<Vec<Scope>> = const { RefCell::new(Vec::new()) }; }
pub(crate) struct ScopeGuard;
impl Drop for ScopeGuard {
    fn drop(&mut self) {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        SCOPES.with(|s| {
            s.borrow_mut().pop();
        });
    }
}

impl DecryptionApp {
    #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
    pub(crate) fn sync_control_windows(&mut self) {}

    pub(crate) fn main_control_scope(&self) -> ScopeGuard {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            let mut registry = self.control_windows.borrow_mut();
            // Background tabs and collapsed panes have no visible body this frame.
            for window in &mut registry.windows {
                if window.tool().is_some() {
                    window.geometry = None;
                }
            }
            SCOPES.with(|s| {
                s.borrow_mut().push(Scope {
                    registry: self.control_windows.clone(),
                    handle: registry.main_handle().into(),
                })
            });
        }
        ScopeGuard
    }
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    pub(crate) fn tool_control_scope(
        &self,
        tool: Tool,
        outer: egui::Rect,
        content: egui::Rect,
    ) -> Option<ScopeGuard> {
        let mut registry = self.control_windows.borrow_mut();
        let window = registry
            .windows
            .iter_mut()
            .find(|window| window.tool() == Some(tool))?;
        window.geometry = Some(WindowGeometry {
            position: outer.min.into(),
            size: content.size().into(),
            outer_position: outer.min.into(),
            outer_size: outer.size().into(),
            units: "viewport-egui-points".into(),
        });
        SCOPES.with(|s| {
            s.borrow_mut().push(Scope {
                registry: self.control_windows.clone(),
                handle: window.handle.clone(),
            })
        });
        Some(ScopeGuard)
    }

    pub(crate) fn centered_dialog<'a>(
        &self,
        kind: &str,
        title: impl Into<egui::WidgetText>,
    ) -> ManagedDialog<'a> {
        let inner = egui::Window::new(title)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .movable(false);
        self.manage_dialog(kind, inner)
    }

    pub(crate) fn manage_dialog<'a>(
        &self,
        kind: &str,
        inner: egui::Window<'a>,
    ) -> ManagedDialog<'a> {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            let registry = self.control_windows.borrow();
            let window = registry
                .find(kind, None)
                .expect("popup registered before rendering");
            ManagedDialog {
                inner: inner.id(window.egui_id()),
                scope: Scope {
                    registry: self.control_windows.clone(),
                    handle: window.handle.clone(),
                },
            }
        }
        #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
        {
            let _ = kind;
            ManagedDialog { inner }
        }
    }
}

pub(crate) struct ManagedDialog<'a> {
    inner: egui::Window<'a>,
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    scope: Scope,
}
impl<'a> ManagedDialog<'a> {
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.inner = self.inner.open(open);
        self
    }
    pub fn default_width(mut self, width: f32) -> Self {
        self.inner = self.inner.default_width(width);
        self
    }
    pub fn default_height(mut self, height: f32) -> Self {
        self.inner = self.inner.default_height(height);
        self
    }
    pub fn resizable(mut self, value: bool) -> Self {
        self.inner = self.inner.resizable(value);
        self
    }
    #[allow(unused_mut)]
    pub fn show<R>(
        mut self,
        ctx: &egui::Context,
        content: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<egui::InnerResponse<Option<R>>> {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            let mut registry = self.scope.registry.borrow_mut();
            if let Some(window) = registry.lookup_mut(&self.scope.handle)
                && let Some(geometry) = &window.geometry
                && let Some(size) = window.requested_size.take()
            {
                // egui includes the dialog frame in its size. The protocol uses content size.
                let outer = [
                    size[0] + geometry.outer_size[0] - geometry.size[0],
                    size[1] + geometry.outer_size[1] - geometry.size[1],
                ];
                self.inner = self.inner.fixed_size(outer);
            }
        }
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        let _scope = {
            SCOPES.with(|s| s.borrow_mut().push(self.scope.clone()));
            ScopeGuard
        };
        let mut content_rect = None;
        let result = self.inner.show(ctx, |ui| {
            let result = content(ui);
            content_rect = Some(ui.min_rect());
            result
        });
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if let Some(response) = &result {
            let outer = response.response.rect;
            let content = content_rect.unwrap_or(outer);
            if let Some(window) = self
                .scope
                .registry
                .borrow_mut()
                .lookup_mut(&self.scope.handle)
            {
                window.geometry = Some(WindowGeometry {
                    position: outer.min.into(),
                    size: content.size().into(),
                    outer_position: outer.min.into(),
                    outer_size: outer.size().into(),
                    units: "viewport-egui-points".into(),
                });
                if window.requested_size.is_some() {
                    ctx.request_discard("measure window chrome before requested content resize");
                    ctx.request_repaint();
                }
            }
        }
        result
    }
}

pub(crate) fn control_id(ui: &egui::Ui, name: &str) -> egui::Id {
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    if let Some(scope) = SCOPES.with(|s| s.borrow().last().cloned()) {
        let mut registry = scope.registry.borrow_mut();
        let generation = registry.generation;
        if let Some(window) = registry.lookup_mut(&scope.handle) {
            let id = window.egui_id().with(generation).with(name);
            if window.focus.as_deref() == Some(name) && !ui.is_sizing_pass() {
                ui.ctx().memory_mut(|memory| memory.request_focus(id));
                if window.tool().is_some() {
                    // The ID is requested immediately before laying out the field.
                    ui.scroll_to_cursor_animation(
                        Some(egui::Align::Min),
                        egui::style::ScrollAnimation::none(),
                    );
                }
                window.focus = None;
            }
            return id;
        }
    }
    ui.make_persistent_id(("control", name))
}

pub(crate) fn scroll_area(ui: &egui::Ui, name: &str, scroll: egui::ScrollArea) -> egui::ScrollArea {
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    if let Some(scope) = SCOPES.with(|s| s.borrow().last().cloned()) {
        let mut registry = scope.registry.borrow_mut();
        let generation = registry.generation;
        if let Some(window) = registry.lookup_mut(&scope.handle) {
            let id = window.egui_id().with(generation).with(("scroll", name));
            let mut scroll = scroll.id_salt(id);
            if let Some(offset) = window.scroll.remove(name) {
                scroll = scroll.scroll_offset(offset.into());
            }
            return scroll;
        }
    }
    scroll.id_salt(ui.make_persistent_id(("scroll", name)))
}

pub(crate) struct ManagedArea {
    inner: egui::Area,
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    scope: Scope,
}
impl DecryptionApp {
    pub(crate) fn popup_area(&self, kind: &str, position: egui::Pos2) -> ManagedArea {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        {
            let registry = self.control_windows.borrow();
            let window = registry
                .find(kind, None)
                .expect("menu registered before rendering");
            ManagedArea {
                inner: egui::Area::new(window.egui_id())
                    .order(egui::Order::Foreground)
                    .movable(false)
                    .fixed_pos(position),
                scope: Scope {
                    registry: self.control_windows.clone(),
                    handle: window.handle.clone(),
                },
            }
        }
        #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
        {
            ManagedArea {
                inner: egui::Area::new(egui::Id::unique(kind))
                    .order(egui::Order::Foreground)
                    .movable(false)
                    .fixed_pos(position),
            }
        }
    }
}
impl ManagedArea {
    pub fn show<R>(
        self,
        ctx: &egui::Context,
        content: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::InnerResponse<R> {
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        let _scope = {
            SCOPES.with(|s| s.borrow_mut().push(self.scope.clone()));
            ScopeGuard
        };
        let response = self.inner.show(ctx, content);
        #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
        if let Some(window) = self
            .scope
            .registry
            .borrow_mut()
            .lookup_mut(&self.scope.handle)
        {
            let rect = response.response.rect;
            window.geometry = Some(WindowGeometry {
                position: rect.min.into(),
                size: rect.size().into(),
                outer_position: rect.min.into(),
                outer_size: rect.size().into(),
                units: "viewport-egui-points".into(),
            });
        }
        response
    }
}

pub(crate) fn focus_response(ui: &egui::Ui, name: &str, response: &egui::Response) {
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    if let Some(scope) = SCOPES.with(|s| s.borrow().last().cloned())
        && let Some(window) = scope.registry.borrow_mut().lookup_mut(&scope.handle)
        && window.focus.as_deref() == Some(name)
        && !ui.is_sizing_pass()
    {
        response.request_focus();
        if window.tool().is_some() {
            response.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
        }
        window.focus = None;
    }
    #[cfg(not(all(feature = "gui-control", not(target_arch = "wasm32"))))]
    let _ = (ui, name, response);
}

#[cfg(all(test, feature = "gui-control", not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use serde_json::json;
    fn render(app: &mut DecryptionApp, ctx: &egui::Context) {
        render_events(app, ctx, vec![]);
    }
    fn render_events(app: &mut DecryptionApp, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1200.0, 900.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
        });
        output.textures_delta.clear();
    }
    fn workspace() -> (DecryptionApp, egui::Context) {
        let mut app = DecryptionApp::default();
        app.session
            .import_texts(
                "cat sat",
                "cat animal",
                "Fixture",
                &tdector_eval::TokenizationRule::default_whitespace(),
            )
            .expect("import test project");
        (app, egui::Context::default())
    }

    fn open(app: &mut DecryptionApp, ctx: &egui::Context, args: serde_json::Value) -> String {
        app.control_execute(ctx, "open", args).expect("open tab")["handle"]
            .as_str()
            .expect("tab handle")
            .to_string()
    }

    fn geometry(app: &DecryptionApp, handle: &str) -> Option<WindowGeometry> {
        app.control_windows
            .borrow()
            .lookup(handle)
            .expect("registered tab")
            .geometry
            .clone()
    }

    #[test]
    fn internal_views_cannot_be_positioned_as_windows() {
        let (mut app, ctx) = workspace();
        let tool = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
        app.error_message = Some("Example error".into());
        render(&mut app, &ctx);
        let dialog = app
            .control_windows
            .borrow()
            .find("error", None)
            .expect("error dialog")
            .handle
            .clone();
        for handle in [tool, dialog] {
            let error = app
                .control_geometry(&ctx, "move", &json!({"handle":handle,"x":100,"y":120}))
                .expect_err("internal coordinates are fixed");
            assert_eq!(error.code, "unsupported_operation");
        }
    }

    fn drag(app: &mut DecryptionApp, ctx: &egui::Context, start: egui::Pos2, delta: egui::Vec2) {
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        render_events(
            app,
            ctx,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
        );
        render_events(
            app,
            ctx,
            vec![egui::Event::PointerMoved(start + delta * 0.5)],
        );
        render_events(app, ctx, vec![egui::Event::PointerMoved(start + delta)]);
        render_events(app, ctx, vec![pointer(start + delta, false)]);
        render(app, ctx);
    }
    #[test]
    fn resizing_a_pane_uses_its_axis_and_releases_the_divider() {
        let (mut app, ctx) = workspace();
        let reference = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
        let definition = open(&mut app, &ctx, json!({"kind":"definition","word":"cat"}));
        render(&mut app, &ctx);
        for handle in [&reference, &definition] {
            app.control_geometry(
                &ctx,
                "resize",
                &json!({"handle":handle,"width":365,"height":310}),
            )
            .expect("resize pane");
        }
        render(&mut app, &ctx);
        render(&mut app, &ctx);
        let bottom = geometry(&app, &reference).expect("bottom pane");
        let left = geometry(&app, &definition).expect("left pane");
        assert!((bottom.outer_size[1] - 310.0).abs() < 2.0, "{bottom:?}");
        assert!(bottom.outer_size[0] > 1100.0);
        assert!((left.outer_size[0] - 365.0).abs() < 2.0, "{left:?}");
        let start = egui::pos2(600.0, bottom.outer_position[1]);
        drag(&mut app, &ctx, start, egui::vec2(0.0, -50.0));
        let after = geometry(&app, &reference).expect("resized bottom pane");
        assert!(
            after.outer_size[1] > bottom.outer_size[1] + 20.0,
            "{after:?}"
        );
    }

    #[test]
    fn focus_selects_a_background_draft_and_keeps_its_handle() {
        let (mut app, ctx) = workspace();
        let draft = open(
            &mut app,
            &ctx,
            json!({"kind":"segment-comment","segment_id":"S1"}),
        );
        let rule = open(&mut app, &ctx, json!({"kind":"new-formation-rule"}));
        render(&mut app, &ctx);
        assert!(geometry(&app, &draft).is_none());
        assert!(geometry(&app, &rule).is_some());
        app.control_geometry(&ctx, "focus", &json!({"handle":draft,"control":"comment"}))
            .expect("focus comment");
        render(&mut app, &ctx);
        render(&mut app, &ctx);
        assert!(geometry(&app, &draft).is_some());
        assert!(geometry(&app, &rule).is_none());
        let registry = app.control_windows.borrow();
        let window = registry.lookup(&draft).expect("original draft");
        let id = window.egui_id().with(registry.generation).with("comment");
        assert_eq!(ctx.memory(|m| m.focused()), Some(id));
        assert!(window.focus.is_none());
    }
    #[test]
    fn focus_raises_the_actual_foreground_menu_layer() {
        let mut app = DecryptionApp::default();
        let ctx = egui::Context::default();
        app.word_menu_popup = Some(("cat".into(), 0, 0, egui::pos2(100.0, 100.0)));
        app.sentence_menu_popup = Some((0, egui::pos2(100.0, 100.0)));
        render(&mut app, &ctx);
        render(&mut app, &ctx);
        let window = app
            .control_windows
            .borrow()
            .find("word-menu", None)
            .unwrap()
            .clone();
        app.control_geometry(&ctx, "focus", &serde_json::json!({"handle":window.handle}))
            .unwrap();
        render(&mut app, &ctx);
        let position = app
            .control_windows
            .borrow()
            .lookup(&window.handle)
            .unwrap()
            .geometry
            .as_ref()
            .unwrap()
            .position;
        assert_eq!(
            ctx.layer_id_at(egui::pos2(position[0] + 10.0, position[1] + 10.0)),
            Some(egui::LayerId::new(
                egui::Order::Foreground,
                window.egui_id()
            ))
        );
        assert!(
            app.control_windows
                .borrow()
                .lookup(&window.handle)
                .unwrap()
                .focus
                .is_none()
        );
    }
    #[test]
    fn focus_and_scroll_are_consumed_once() {
        let (mut app, ctx) = workspace();
        let comment = open(
            &mut app,
            &ctx,
            json!({"kind":"segment-comment","segment_id":"S1"}),
        );
        let reference = open(&mut app, &ctx, json!({"kind":"references","word":"cat"}));
        app.control_geometry(
            &ctx,
            "focus",
            &serde_json::json!({"handle":comment,"control":"comment"}),
        )
        .unwrap();
        app.control_geometry(
            &ctx,
            "scroll",
            &serde_json::json!({"handle":reference,"area":"content","x":0,"y":200}),
        )
        .unwrap();
        render(&mut app, &ctx);
        render(&mut app, &ctx);
        let registry = app.control_windows.borrow();
        assert!(registry.lookup(&comment).unwrap().focus.is_none());
        let control_id = registry
            .lookup(&comment)
            .unwrap()
            .egui_id()
            .with(registry.generation)
            .with("comment");
        assert_eq!(ctx.memory(|m| m.focused()), Some(control_id));
        assert!(registry.lookup(&reference).unwrap().scroll.is_empty());
    }
}

pub(crate) fn focus_requested(name: &str) -> bool {
    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    if let Some(scope) = SCOPES.with(|s| s.borrow().last().cloned()) {
        return scope
            .registry
            .borrow()
            .lookup(&scope.handle)
            .is_some_and(|window| window.focus.as_deref() == Some(name));
    }
    let _ = name;
    false
}
