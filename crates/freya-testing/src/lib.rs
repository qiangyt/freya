//! Testing utilities for Freya applications.
//!
//! Simulate your app execution in a headless environment.
//!
//! Use [launch_test] or [TestingRunner] to instantiate a headless testing runner.
//!
//! # Examples
//!
//! Basic usage:
//!
//! ```rust,no_run
//! use freya::prelude::*;
//! use freya_testing::TestingRunner;
//!
//! fn app() -> impl IntoElement {
//!     let mut state = use_consume::<State<i32>>();
//!     rect().on_mouse_up(move |_| *state.write() += 1)
//! }
//!
//! fn main() {
//!     let (mut test, state) = TestingRunner::new(
//!         app,
//!         (300., 300.).into(),
//!         |runner| runner.provide_root_context(|| State::create(0)),
//!         1.,
//!     );
//!     test.sync_and_update();
//!     // Simulate a mouse click
//!     test.click_cursor((15., 15.));
//!     assert_eq!(*state.peek(), 1);
//! }
//! ```
//!
//! For a runnable example see `examples/testing_events.rs` in the repository.

use std::{
    borrow::Cow,
    cell::{
        Cell,
        RefCell,
    },
    collections::HashMap,
    fs::File,
    io::Write,
    path::PathBuf,
    rc::Rc,
    time::{
        Duration,
        Instant,
    },
};

use freya_clipboard::copypasta::{
    ClipboardContext,
    ClipboardProvider,
};
use freya_components::{
    cache::AssetCacher,
    integration::integration,
};
use freya_core::{
    integration::*,
    prelude::*,
};
use freya_engine::prelude::{
    EncodedImageFormat,
    FontCollection,
    FontMgr,
    SkData,
    TypefaceFontProvider,
    raster_n32_premul,
};
use ragnarok::{
    CursorPoint,
    EventsExecutorRunner,
    EventsMeasurerRunner,
    NodesState,
};
use torin::prelude::{
    LayoutNode,
    Size2D,
};

pub mod prelude {
    pub use freya_core::{
        events::platform::*,
        prelude::*,
    };

    pub use crate::{
        DocRunner,
        RedrawCount,
        TestingRunner,
        launch_doc,
        launch_test,
    };
}

/// Headless redraw observation: everything this runner saw that freya-winit
/// would have turned into a `window.request_redraw()` call.
///
/// Two sources, mirroring freya-winit's renderer:
/// - [`RedrawCount::requests`]: explicit `UserEvent::RequestRedraw` events the
///   app sent through the `Platform` sender (freya-terminal output, animation
///   hooks, ...). In freya-winit these land on `app.window.request_redraw()`
///   (renderer.rs, `UserEvent::RequestRedraw` arm); here they are only counted.
/// - [`RedrawCount::mutation_batches`]: `sync_and_update` rounds whose mutation
///   batch would have requested a redraw in freya-winit's `PollRunner`
///   (`needs_render` or `needs_accessibility` on the applied mutations). This
///   is the "a UI change happened" source that headless otherwise has no face
///   for: a plain state write produces NO `RequestRedraw` event, the winit
///   renderer derives the redraw from the mutation batch instead.
///
/// Counts accumulate for the runner's whole life (the initial mount batch
/// included). Read them with [`TestingRunner::redraw_count`].
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct RedrawCount {
    pub requests: u64,
    pub mutation_batches: u64,
}

impl RedrawCount {
    /// Both sources together: the total number of redraws a real window would
    /// have been asked for.
    pub fn total(&self) -> u64 {
        self.requests + self.mutation_batches
    }
}

type DocRunnerHook = Box<dyn FnOnce(&mut TestingRunner)>;

pub struct DocRunner {
    app: AppComponent,
    size: Size2D,
    scale_factor: f64,
    hook: Option<DocRunnerHook>,
    image_path: PathBuf,
}

impl DocRunner {
    pub fn render(self) {
        let (mut test, _) = TestingRunner::new(self.app, self.size, |_| {}, self.scale_factor);
        if let Some(hook) = self.hook {
            (hook)(&mut test);
        }
        test.render_to_file(self.image_path);
    }

    pub fn with_hook(mut self, hook: impl FnOnce(&mut TestingRunner) + 'static) -> Self {
        self.hook = Some(Box::new(hook));
        self
    }

    pub fn with_image_path(mut self, image_path: PathBuf) -> Self {
        self.image_path = image_path;
        self
    }

    pub fn with_scale_factor(mut self, scale_factor: f64) -> Self {
        self.scale_factor = scale_factor;
        self
    }

    pub fn with_size(mut self, size: Size2D) -> Self {
        self.size = size;
        self
    }
}

pub fn launch_doc(app: impl Into<AppComponent>, path: impl Into<PathBuf>) -> DocRunner {
    DocRunner {
        app: app.into(),
        size: Size2D::new(250., 250.),
        scale_factor: 1.0,
        hook: None,
        image_path: path.into(),
    }
}

pub fn launch_test(app: impl Into<AppComponent>) -> TestingRunner {
    TestingRunner::new(app, Size2D::new(500., 500.), |_| {}, 1.0).0
}

pub struct TestingRunner {
    nodes_state: NodesState<NodeId>,
    runner: Runner,
    tree: Rc<RefCell<Tree>>,
    size: Size2D,

    accessibility: AccessibilityTree,

    /// The accesskit node each live accessibility id was last emitted with
    /// (`init` or an incremental update). See [`TestingRunner::emitted_node`].
    emitted_nodes: HashMap<accesskit::NodeId, accesskit::Node>,

    events_receiver: futures_channel::mpsc::UnboundedReceiver<EventsChunk>,
    events_sender: futures_channel::mpsc::UnboundedSender<EventsChunk>,

    requested_focus_strategy: Rc<RefCell<Option<AccessibilityFocusStrategy>>>,

    font_manager: FontMgr,
    font_collection: FontCollection,

    platform: Platform,

    animation_clock: AnimationClock,
    ticker_sender: RenderingTickerSender,

    /// Shared with the `Platform` sender closure below: explicit
    /// `UserEvent::RequestRedraw` observations.
    redraw_count: Rc<Cell<RedrawCount>>,

    default_fonts: Vec<Cow<'static, str>>,
    scale_factor: f64,
}

impl TestingRunner {
    pub fn new<T>(
        app: impl Into<AppComponent>,
        size: Size2D,
        hook: impl FnOnce(&mut Runner) -> T,
        scale_factor: f64,
    ) -> (Self, T) {
        let (events_sender, events_receiver) = futures_channel::mpsc::unbounded();
        let app = app.into();
        let mut runner = Runner::new(move || integration(app.clone()).into_element());

        runner.provide_root_context(ScreenReader::new);

        let (ticker_sender, ticker) = RenderingTicker::new();
        runner.provide_root_context(|| ticker);

        let animation_clock = runner.provide_root_context(AnimationClock::new);

        runner.provide_root_context(AssetCacher::create);

        let tree = Tree::default();
        let tree = Rc::new(RefCell::new(tree));

        let requested_focus_strategy: Rc<RefCell<Option<AccessibilityFocusStrategy>>> =
            Rc::new(RefCell::new(None));

        let redraw_count = Rc::new(Cell::new(RedrawCount::default()));

        let platform = runner.provide_root_context({
            let requested_focus_strategy = requested_focus_strategy.clone();
            let redraw_count = redraw_count.clone();
            || Platform {
                focused_accessibility_id: State::create(ACCESSIBILITY_ROOT_ID),
                focused_accessibility_node: State::create(accesskit::Node::new(
                    accesskit::Role::Window,
                )),
                root_size: State::create(size),
                scale_factor: State::create(scale_factor),
                navigation_mode: State::create(NavigationMode::NotKeyboard),
                preferred_theme: State::create(PreferredTheme::Light),
                is_app_focused: State::create(true),
                accent_color: State::create(AccentColor::default()),
                sender: Rc::new(move |user_event| {
                    match user_event {
                        UserEvent::RequestRedraw => {
                            redraw_count.set(RedrawCount {
                                requests: redraw_count.get().requests + 1,
                                ..redraw_count.get()
                            });
                        }
                        UserEvent::FocusAccessibilityNode(strategy) => {
                            requested_focus_strategy.borrow_mut().replace(strategy);
                        }
                        UserEvent::SetCursorIcon(_) => {
                            // Nothing
                        }
                        UserEvent::Erased(_) => {
                            // Nothing
                        }
                    }
                }),
            }
        });

        runner.provide_root_context(|| {
            let clipboard: Option<Box<dyn ClipboardProvider>> = ClipboardContext::new()
                .ok()
                .map(|c| Box::new(c) as Box<dyn ClipboardProvider>);

            State::create(clipboard)
        });

        runner.provide_root_context(|| tree.borrow().accessibility_generator.clone());

        let hook_result = hook(&mut runner);

        let mut font_collection = FontCollection::new();
        let def_mgr = FontMgr::default();
        let provider = TypefaceFontProvider::new();
        let font_manager: FontMgr = provider.into();
        font_collection.set_default_font_manager(def_mgr, None);
        font_collection.set_dynamic_font_manager(font_manager.clone());
        font_collection.paragraph_cache_mut().turn_on(false);

        runner.provide_root_context(|| font_collection.clone());

        let nodes_state = NodesState::default();
        let accessibility = AccessibilityTree::default();

        let mut runner = Self {
            runner,
            tree,
            size,

            accessibility,
            emitted_nodes: HashMap::new(),
            platform,

            nodes_state,
            events_receiver,
            events_sender,

            requested_focus_strategy,

            font_manager,
            font_collection,

            animation_clock,
            ticker_sender,

            redraw_count,

            default_fonts: default_fonts(),
            scale_factor,
        };

        runner.sync_and_update();

        (runner, hook_result)
    }

    pub fn set_fonts(&mut self, fonts: HashMap<&str, &[u8]>) {
        let mut provider = TypefaceFontProvider::new();
        for (font_name, font_data) in fonts {
            let ft_type = self
                .font_collection
                .fallback_manager()
                .unwrap()
                .new_from_data(font_data, None)
                .unwrap_or_else(|| panic!("Failed to load font {font_name}."));
            provider.register_typeface(ft_type, Some(font_name));
        }
        let font_manager: FontMgr = provider.into();
        self.font_manager = font_manager.clone();
        self.font_collection.set_dynamic_font_manager(font_manager);
    }

    pub fn set_default_fonts(&mut self, fonts: &[Cow<'static, str>]) {
        self.default_fonts.clear();
        self.default_fonts.extend_from_slice(fonts);
        self.tree.borrow_mut().layout.reset();
        self.tree.borrow_mut().text_cache.reset();
        self.tree.borrow_mut().measure_layout(
            self.size,
            &mut self.font_collection,
            &self.font_manager,
            &self.events_sender,
            self.scale_factor,
            &self.default_fonts,
        );
        self.tree.borrow_mut().accessibility_diff.clear();
        self.accessibility.focused_id = ACCESSIBILITY_ROOT_ID;
        self.accessibility.init(&mut self.tree.borrow_mut());
        self.sync_and_update();
    }

    pub async fn handle_events(&mut self) {
        self.runner.handle_events().await
    }

    /// The redraw observations accumulated so far (see [`RedrawCount`]). A
    /// growing count means the app is still producing redraw-worthy work; a
    /// count that stops growing while the app has pending work is the headless
    /// witness of a "redraws stop being requested" failure.
    pub fn redraw_count(&self) -> RedrawCount {
        self.redraw_count.get()
    }

    /// The bounds most recently emitted for this node by the accessibility
    /// update pass. Returns `None` when the node has not been emitted yet.
    pub fn emitted_bounds(&self, node: &TestingNode) -> Option<accesskit::Rect> {
        self.accessibility.bounds_cache.get(&node.id).cloned()
    }

    /// The accesskit node most recently emitted for this node by the
    /// accessibility update pass: what an assistive technology consumer
    /// received for it. Returns `None` when nothing has been emitted for the
    /// node's current id.
    ///
    /// Unlike the element's own accessibility data, this is the node after
    /// the tree pass (children, bounds, inner text and focus action applied),
    /// and it only changes when an update actually carries the node again.
    pub fn emitted_node(&self, node: &TestingNode) -> Option<&accesskit::Node> {
        let tree = self.tree.borrow();
        let id = tree.accessibility_state.get(&node.id)?.a11y_id;
        self.emitted_nodes.get(&id)
    }

    /// Keep the emitted-node record in step with an update pass: ids the pass
    /// removed leave the record, the nodes it carried replace their entries.
    fn record_emitted_nodes(&mut self, update: &accesskit::TreeUpdate) {
        self.emitted_nodes
            .retain(|id, _| self.accessibility.map.contains_key(id));
        for (id, node) in &update.nodes {
            self.emitted_nodes.insert(*id, node.clone());
        }
    }

    /// Resize the headless window: the faithful mirror of freya-winit's
    /// `WindowEvent::Resized` -> `RedrawRequested` sequence (renderer.rs).
    ///
    /// winit semantics being mirrored, step by step:
    /// 1. `Resized`: force a full re-layout on the new size
    ///    (`layout.clear_dirty()` + `layout.invalidate(NodeId::ROOT)`),
    /// 2. arm the bounds-sync scan and queue the accessibility pass via the
    ///    shared decision every layout-only path in freya-winit uses
    ///    (`freya_core::accessibility::task::on_layout_only_change`) -- the
    ///    layout-shift fix: a resize frame carries no mutation, so without
    ///    this the consumer keeps serving the pre-resize geometry until the
    ///    next mutation frame -- measured as a ~12s freeze on the
    ///    putala-desktop probe, a 140ms mixed-generation window headless,
    /// 3. `RedrawRequested`: `measure_layout` on the new size, then run the
    ///    queued accessibility pass in the same frame (freya-testing has no
    ///    task queue to park it in, so "queued" and "run" are the same call --
    ///    in winit the task sits in `accessibility_tasks_for_next_render`
    ///    until the redraw takes it).
    ///
    /// After this call returns, every mover's fresh bounds are already
    /// emitted to the consumer (see [`TestingRunner::emitted_bounds`]).
    pub fn resize(&mut self, size: Size2D) {
        self.size = size;
        {
            let mut tree = self.tree.borrow_mut();
            tree.layout.clear_dirty();
            tree.layout.invalidate(NodeId::ROOT);
        }
        // The Resized half's decision, from the same source freya-winit's
        // renderer calls (mirror drift surface: zero).
        let owed_pass = on_layout_only_change(&mut self.accessibility);
        self.tree.borrow_mut().measure_layout(
            self.size,
            &mut self.font_collection,
            &self.font_manager,
            &self.events_sender,
            self.scale_factor,
            &self.default_fonts,
        );
        // The RedrawRequested half takes the queued task and runs it; the
        // tail below IS that execution, so pin what it executes.
        assert!(
            matches!(owed_pass, AccessibilityTask::ProcessUpdate { mode: None }),
            "resize must run the ProcessUpdate pass the shared decision queued"
        );
        // Same tail as `sync_and_update` (and winit's `AccessibilityTask::
        // ProcessUpdate` arm): publish the focused node / IME cursor area.
        let accessibility_update = self
            .accessibility
            .process_updates(&mut self.tree.borrow_mut(), &self.events_sender);
        self.record_emitted_nodes(&accessibility_update);
        self.platform
            .focused_accessibility_id
            .set_if_modified(accessibility_update.focus);
        let node_id = self.accessibility.focused_node_id().unwrap();
        let tree = self.tree.borrow();
        let layout_node = tree.layout.get(&node_id).unwrap();
        self.platform
            .focused_accessibility_node
            .set_if_modified(AccessibilityTree::create_node(node_id, layout_node, &tree));
    }

    pub fn handle_events_immediately(&mut self) {
        self.runner.handle_events_immediately()
    }

    pub fn sync_and_update(&mut self) {
        if let Some(strategy) = self.requested_focus_strategy.borrow_mut().take() {
            self.tree
                .borrow_mut()
                .accessibility_diff
                .request_focus(strategy);
        }

        while let Ok(events_chunk) = self.events_receiver.try_recv() {
            match events_chunk {
                EventsChunk::Processed(processed_events) => {
                    let events_executor_adapter = EventsExecutorAdapter {
                        runner: &mut self.runner,
                    };
                    events_executor_adapter.run(&mut self.nodes_state, processed_events);
                }
                EventsChunk::Batch(events) => {
                    for event in events {
                        self.runner.handle_event(
                            event.node_id,
                            event.name,
                            event.data,
                            event.bubbles,
                        );
                    }
                }
            }
        }

        let mutations = self.runner.sync_and_update();
        let result = self
            .runner
            .run_in(|| self.tree.borrow_mut().apply_mutations(mutations));
        // The mutation batch is the face freya-winit's PollRunner derives its
        // `window.request_redraw()` calls from (`needs_render` -> force layout
        // + redraw, `needs_accessibility` -> accessibility task + redraw); a
        // batch that would have redrawn a real window counts here.
        if result.needs_render || result.needs_accessibility {
            let count = self.redraw_count.get();
            self.redraw_count.set(RedrawCount {
                mutation_batches: count.mutation_batches + 1,
                ..count
            });
        }
        // Mirror freya-winit's PollRunner: a frame that carried a LAYOUT or
        // ACCESSIBILITY mutation arms the bounds-sync scan so a layout-only
        // mover is re-emitted with fresh bounds immediately (not throttled
        // away) -- the terminal close-button defect's fix.
        if result.needs_accessibility {
            self.accessibility.arm_bounds_scan();
        }
        self.tree.borrow_mut().measure_layout(
            self.size,
            &mut self.font_collection,
            &self.font_manager,
            &self.events_sender,
            self.scale_factor,
            &self.default_fonts,
        );

        let accessibility_update = self
            .accessibility
            .process_updates(&mut self.tree.borrow_mut(), &self.events_sender);
        self.record_emitted_nodes(&accessibility_update);

        self.platform
            .focused_accessibility_id
            .set_if_modified(accessibility_update.focus);
        let node_id = self.accessibility.focused_node_id().unwrap();
        let tree = self.tree.borrow();
        let layout_node = tree.layout.get(&node_id).unwrap();
        self.platform
            .focused_accessibility_node
            .set_if_modified(AccessibilityTree::create_node(node_id, layout_node, &tree));
    }

    /// Poll async tasks and events every `step` time for a total time of `duration`.
    /// This is useful for animations for instance.
    pub fn poll(&mut self, step: Duration, duration: Duration) {
        let started = Instant::now();
        while started.elapsed() < duration {
            self.handle_events_immediately();
            self.sync_and_update();
            std::thread::sleep(step);
            self.ticker_sender.send(()).ok();
        }
    }

    /// Poll async tasks and events every `step`, N times.
    /// This is useful for animations for instance.
    pub fn poll_n(&mut self, step: Duration, times: u32) {
        for _ in 0..times {
            self.handle_events_immediately();
            self.sync_and_update();
            std::thread::sleep(step);
            self.ticker_sender.send(()).ok();
        }
    }

    pub fn send_event(&mut self, platform_event: PlatformEvent) {
        let mut events_measurer_adapter = EventsMeasurerAdapter {
            tree: &mut self.tree.borrow_mut(),
            scale_factor: self.scale_factor,
        };
        let processed_events = events_measurer_adapter.run(
            &mut vec![platform_event],
            &mut self.nodes_state,
            self.accessibility.focused_node_id(),
        );
        self.events_sender
            .unbounded_send(EventsChunk::Processed(processed_events))
            .unwrap();
    }

    pub fn move_cursor(&mut self, cursor: impl Into<CursorPoint>) {
        self.send_event(PlatformEvent::Mouse {
            name: MouseEventName::MouseMove,
            cursor: cursor.into(),
            button: Some(MouseButton::Left),
        })
    }

    pub fn write_text(&mut self, text: impl ToString) {
        let text = text.to_string();
        self.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Character(text),
            code: Code::Unidentified,
            modifiers: Modifiers::default(),
        });
        self.sync_and_update();
    }

    pub fn press_key(&mut self, key: Key) {
        self.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key,
            code: Code::Unidentified,
            modifiers: Modifiers::default(),
        });
        self.sync_and_update();
    }

    pub fn press_cursor(&mut self, cursor: impl Into<CursorPoint>) {
        let cursor = cursor.into();
        self.send_event(PlatformEvent::Mouse {
            name: MouseEventName::MouseDown,
            cursor,
            button: Some(MouseButton::Left),
        });
        self.sync_and_update();
    }

    pub fn release_cursor(&mut self, cursor: impl Into<CursorPoint>) {
        let cursor = cursor.into();
        self.send_event(PlatformEvent::Mouse {
            name: MouseEventName::MouseUp,
            cursor,
            button: Some(MouseButton::Left),
        });
        self.sync_and_update();
    }

    pub fn click_cursor(&mut self, cursor: impl Into<CursorPoint>) {
        let cursor = cursor.into();
        self.send_event(PlatformEvent::Mouse {
            name: MouseEventName::MouseDown,
            cursor,
            button: Some(MouseButton::Left),
        });
        self.sync_and_update();
        self.send_event(PlatformEvent::Mouse {
            name: MouseEventName::MouseUp,
            cursor,
            button: Some(MouseButton::Left),
        });
        self.sync_and_update();
    }

    pub fn press_touch(&mut self, location: impl Into<CursorPoint>) {
        self.send_event(PlatformEvent::Touch {
            name: TouchEventName::TouchStart,
            location: location.into(),
            finger_id: 0,
            phase: TouchPhase::Started,
            force: None,
        });
        self.sync_and_update();
    }

    pub fn move_touch(&mut self, location: impl Into<CursorPoint>) {
        self.send_event(PlatformEvent::Touch {
            name: TouchEventName::TouchMove,
            location: location.into(),
            finger_id: 0,
            phase: TouchPhase::Moved,
            force: None,
        });
        self.sync_and_update();
    }

    pub fn release_touch(&mut self, location: impl Into<CursorPoint>) {
        self.send_event(PlatformEvent::Touch {
            name: TouchEventName::TouchEnd,
            location: location.into(),
            finger_id: 0,
            phase: TouchPhase::Ended,
            force: None,
        });
        self.sync_and_update();
    }

    pub fn scroll(&mut self, cursor: impl Into<CursorPoint>, scroll: impl Into<CursorPoint>) {
        let cursor = cursor.into();
        let scroll = scroll.into();
        self.send_event(PlatformEvent::Wheel {
            name: WheelEventName::Wheel,
            scroll,
            cursor,
            source: WheelSource::Device,
        });
        self.sync_and_update();
    }

    pub fn animation_clock(&mut self) -> &mut AnimationClock {
        &mut self.animation_clock
    }

    pub fn render(&mut self) -> SkData {
        let mut surface = raster_n32_premul((self.size.width as i32, self.size.height as i32))
            .expect("Failed to create the surface.");

        let render_pipeline = RenderPipeline {
            font_collection: &mut self.font_collection,
            font_manager: &self.font_manager,
            tree: &self.tree.borrow(),
            canvas: surface.canvas(),
            scale_factor: self.scale_factor,
            background: Color::WHITE,
        };
        render_pipeline.render();

        let image = surface.image_snapshot();
        let mut context = surface.direct_context();
        image
            .encode(context.as_mut(), EncodedImageFormat::PNG, None)
            .expect("Failed to encode the snapshot.")
    }

    pub fn render_to_file(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();

        let image = self.render();

        let mut snapshot_file = File::create(path).expect("Failed to create the snapshot file.");

        snapshot_file
            .write_all(&image)
            .expect("Failed to save the snapshot file.");
    }

    pub fn find<T>(
        &self,
        matcher: impl Fn(TestingNode, &dyn ElementExt) -> Option<T>,
    ) -> Option<T> {
        let mut matched = None;
        {
            let tree = self.tree.borrow();
            tree.traverse_depth(|id| {
                if matched.is_some() {
                    return;
                }
                let element = tree.elements.get(&id).unwrap();
                let node = TestingNode {
                    tree: self.tree.clone(),
                    id,
                };
                matched = matcher(node, element.as_ref());
            });
        }

        matched
    }

    pub fn find_many<T>(
        &self,
        matcher: impl Fn(TestingNode, &dyn ElementExt) -> Option<T>,
    ) -> Vec<T> {
        let mut matched = Vec::new();
        {
            let tree = self.tree.borrow();
            tree.traverse_depth(|id| {
                let element = tree.elements.get(&id).unwrap();
                let node = TestingNode {
                    tree: self.tree.clone(),
                    id,
                };
                if let Some(result) = matcher(node, element.as_ref()) {
                    matched.push(result);
                }
            });
        }

        matched
    }
}

pub struct TestingNode {
    tree: Rc<RefCell<Tree>>,
    id: NodeId,
}

impl TestingNode {
    pub fn layout(&self) -> LayoutNode {
        self.tree.borrow().layout.get(&self.id).cloned().unwrap()
    }

    pub fn children(&self) -> Vec<Self> {
        let children = self
            .tree
            .borrow()
            .children
            .get(&self.id)
            .cloned()
            .unwrap_or_default();

        children
            .into_iter()
            .map(|child_id| Self {
                id: child_id,
                tree: self.tree.clone(),
            })
            .collect()
    }

    pub fn is_visible(&self) -> bool {
        let layout = self.layout();
        let effect_state = self
            .tree
            .borrow()
            .effect_state
            .get(&self.id)
            .cloned()
            .unwrap();

        effect_state.is_visible(&self.tree.borrow().layout, &layout.area)
    }

    pub fn element(&self) -> Rc<dyn ElementExt> {
        self.tree
            .borrow()
            .elements
            .get(&self.id)
            .cloned()
            .expect("Element does not exist.")
    }
}
