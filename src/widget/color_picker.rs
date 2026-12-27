use iced::Length::{self, *};
use iced::advanced::Layout;
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::widget::{Space, column, container, row};
use iced::{
    Color, Point, Rectangle, Size, Vector, advanced, border, mouse, touch,
};
use palette::{Hsva, RgbHue};

use super::{Container, Element, Renderer, decorate};
use crate::theme::Theme;

const HANDLE_RADIUS: f32 = 10.0;
const SLIDER_HEIGHT: f32 = 15.0;

#[derive(Debug, Clone, Copy)]
enum ActiveDrag {
    Grid,
    Line,
}

#[derive(Debug, Default)]
struct WallpaperPickerState {
    initialized: bool,
    hue: f32,
    value: f32,
    saturation: f32,
    last_emitted: Option<Color>,
    dragging: Option<ActiveDrag>,
}

fn sync_wallpaper_state(state: &mut WallpaperPickerState, color: Color) {
    if !state.initialized {
        let hsva = data::appearance::theme::to_hsva(color);
        state.hue = hsva.hue.into_positive_degrees();
        state.saturation = hsva.saturation;
        state.value = hsva.value;
        state.initialized = true;
    } else if state.dragging.is_none() {
        let changed = match state.last_emitted {
            Some(emitted) => {
                let tolerance = 2.0 / 255.0;
                (color.r - emitted.r).abs() > tolerance
                    || (color.g - emitted.g).abs() > tolerance
                    || (color.b - emitted.b).abs() > tolerance
            }
            None => true,
        };

        if changed {
            let hsva = data::appearance::theme::to_hsva(color);
            if hsva.saturation > 0.01 && hsva.value > 0.01 {
                state.hue = hsva.hue.into_positive_degrees();
            }
            if hsva.value > 0.01 {
                state.saturation = hsva.saturation;
            }
            state.value = hsva.value;
        }
    }
}

fn wallpaper_grid_color_at(
    state: &mut WallpaperPickerState,
    pos: Point,
    grid_bounds: Rectangle,
) -> Color {
    let usable_grid_w = (grid_bounds.width - 14.0).max(1.0);
    let usable_grid_h = (grid_bounds.height - 14.0).max(1.0);
    let nx =
        ((pos.x - (grid_bounds.x + 7.0)) / usable_grid_w).clamp(0.0, 1.0);
    let ny =
        ((pos.y - (grid_bounds.y + 7.0)) / usable_grid_h).clamp(0.0, 1.0);

    state.hue = if nx >= 1.0 { 359.9999 } else { nx * 360.0 };
    state.value = 1.0 - ny;

    let out = data::appearance::theme::from_hsva(Hsva::new_srgb(
        state.hue,
        state.saturation,
        state.value,
        1.0,
    ));
    state.last_emitted = Some(out);
    out
}

fn wallpaper_line_color_at(
    state: &mut WallpaperPickerState,
    pos: Point,
    line_bounds: Rectangle,
) -> Color {
    let usable_line_w = (line_bounds.width - 12.0).max(1.0);
    let sx =
        ((pos.x - (line_bounds.x + 6.0)) / usable_line_w).clamp(0.0, 1.0);

    state.saturation = sx;

    let out = data::appearance::theme::from_hsva(Hsva::new_srgb(
        state.hue,
        state.saturation,
        state.value,
        1.0,
    ));
    state.last_emitted = Some(out);
    out
}

pub fn wallpaper_color_picker<'a, Message: 'a>(
    color: Color,
    on_color: impl Fn(Color) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    decorate(
        column![
            Space::new().width(Fill).height(Fill),
            Space::new().width(Fill).height(14.0),
        ]
        .spacing(8),
    )
    .layout(
        move |state: &mut WallpaperPickerState,
              inner: &mut Element<'a, Message>,
              tree: &mut advanced::widget::Tree,
              renderer: &Renderer,
              limits: &advanced::layout::Limits| {
            sync_wallpaper_state(state, color);
            inner.as_widget_mut().layout(tree, renderer, limits);
        },
    )
    .update(
        move |state: &mut WallpaperPickerState,
              _inner: &mut Element<'a, Message>,
              tree: &mut advanced::widget::Tree,
              event: &iced::Event,
              layout: advanced::Layout,
              cursor: advanced::mouse::Cursor,
              _renderer: &Renderer,
              shell: &mut advanced::Shell<'_, Message>,
              _viewport: &iced::Rectangle| {
            sync_wallpaper_state(state, color);

            let mut children = layout.iter(&tree.children);
            let grid_bounds = children
                .next()
                .map(|(child_layout, _)| child_layout.bounds())
                .unwrap_or_else(|| layout.bounds());
            let line_bounds = children
                .next()
                .map(|(child_layout, _)| child_layout.bounds())
                .unwrap_or(grid_bounds);

            match event {
                iced::Event::Mouse(mouse::Event::ButtonPressed {
                    button: mouse::Button::Left,
                    ..
                })
                | iced::Event::Touch(touch::Event::FingerPressed {
                    ..
                }) => {
                    let pos = match event {
                        iced::Event::Touch(
                            touch::Event::FingerPressed { position, .. },
                        ) => Some(*position),
                        _ => cursor.position(),
                    };

                    if let Some(pos) = pos {
                        if grid_bounds.contains(pos) {
                            state.dragging = Some(ActiveDrag::Grid);
                            let out = wallpaper_grid_color_at(
                                state,
                                pos,
                                grid_bounds,
                            );
                            shell.publish((on_color)(out));
                        } else if line_bounds.contains(pos) {
                            state.dragging = Some(ActiveDrag::Line);
                            let out = wallpaper_line_color_at(
                                state,
                                pos,
                                line_bounds,
                            );
                            shell.publish((on_color)(out));
                        }
                    }
                }
                iced::Event::Mouse(mouse::Event::CursorMoved {
                    position,
                })
                | iced::Event::Touch(touch::Event::FingerMoved {
                    position,
                    ..
                }) => {
                    if let Some(drag) = state.dragging {
                        match drag {
                            ActiveDrag::Grid => {
                                let out = wallpaper_grid_color_at(
                                    state,
                                    *position,
                                    grid_bounds,
                                );
                                shell.publish((on_color)(out));
                            }
                            ActiveDrag::Line => {
                                let out = wallpaper_line_color_at(
                                    state,
                                    *position,
                                    line_bounds,
                                );
                                shell.publish((on_color)(out));
                            }
                        }
                    }
                }
                iced::Event::Mouse(mouse::Event::ButtonReleased(
                    mouse::Button::Left,
                ))
                | iced::Event::Touch(touch::Event::FingerLifted { .. })
                | iced::Event::Touch(touch::Event::FingerLost { .. }) => {
                    state.dragging = None;
                }
                _ => {}
            }
        },
    )
    .draw(
        move |state: &WallpaperPickerState,
              _inner: &Element<'a, Message>,
              tree: &iced::advanced::widget::Tree,
              renderer: &mut Renderer,
              theme: &Theme,
              _style: &iced::advanced::renderer::Style,
              layout: Layout,
              _cursor: iced::advanced::mouse::Cursor,
              viewport: &iced::Rectangle| {
            let mut children = layout.iter(&tree.children);
            let grid_bounds = children
                .next()
                .map(|(child_layout, _)| child_layout.bounds())
                .unwrap_or_else(|| layout.bounds());
            let line_bounds = children
                .next()
                .map(|(child_layout, _)| child_layout.bounds())
                .unwrap_or(grid_bounds);

            let usable_grid_w = (grid_bounds.width - 14.0).max(1.0);
            let usable_grid_h = (grid_bounds.height - 14.0).max(1.0);
            let usable_line_w = (line_bounds.width - 12.0).max(1.0);

            let grid_w = grid_bounds.width.round().max(1.0) as usize;
            let grid_h = grid_bounds.height.round().max(1.0) as usize;

            for x in 0..grid_w {
                let nx = if grid_w <= 1 {
                    0.0
                } else {
                    x as f32 / (grid_w - 1) as f32
                };
                let hue = if nx >= 1.0 { 359.9999 } else { nx * 360.0 };

                for y in 0..grid_h {
                    let ny = if grid_h <= 1 {
                        0.0
                    } else {
                        y as f32 / (grid_h - 1) as f32
                    };
                    let value = 1.0 - ny;
                    let cell = data::appearance::theme::from_hsva(
                        Hsva::new_srgb(hue, 1.0, value, 1.0),
                    );

                    renderer.fill_quad(
                        Quad {
                            bounds: Rectangle {
                                x: grid_bounds.x + x as f32,
                                y: grid_bounds.y + y as f32,
                                width: 1.0,
                                height: 1.0,
                            },
                            border: iced::Border::default(),
                            shadow: iced::Shadow::default(),
                            snap: true,
                        },
                        cell,
                    );
                }
            }

            let radius = 10.0_f32;
            let bg = if crate::screen::dashboard::line_skin_enabled() {
                theme.styles().general.background
            } else {
                theme.styles().buffer.background_text_input
            };
            let r = radius.ceil() as i32;
            for dy in 0..r {
                for dx in 0..r {
                    let dist_x = radius - (dx as f32 + 0.5);
                    let dist_y = radius - (dy as f32 + 0.5);
                    if dist_x * dist_x + dist_y * dist_y > radius * radius {
                        for (px, py) in [
                            (
                                grid_bounds.x + dx as f32,
                                grid_bounds.y + dy as f32,
                            ),
                            (
                                grid_bounds.x + grid_bounds.width
                                    - dx as f32
                                    - 1.0,
                                grid_bounds.y + dy as f32,
                            ),
                            (
                                grid_bounds.x + dx as f32,
                                grid_bounds.y + grid_bounds.height
                                    - dy as f32
                                    - 1.0,
                            ),
                            (
                                grid_bounds.x + grid_bounds.width
                                    - dx as f32
                                    - 1.0,
                                grid_bounds.y + grid_bounds.height
                                    - dy as f32
                                    - 1.0,
                            ),
                        ] {
                            renderer.fill_quad(
                                Quad {
                                    bounds: Rectangle {
                                        x: px,
                                        y: py,
                                        width: 1.0,
                                        height: 1.0,
                                    },
                                    border: iced::Border::default(),
                                    shadow: iced::Shadow::default(),
                                    snap: true,
                                },
                                bg,
                            );
                        }
                    }
                }
            }

            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: line_bounds.x,
                        y: line_bounds.center_y() - 0.75,
                        width: line_bounds.width,
                        height: 1.5,
                    },
                    border: iced::Border::default(),
                    shadow: iced::Shadow::default(),
                    snap: true,
                },
                Color::WHITE,
            );

            let grid_center = Point::new(
                grid_bounds.x + 7.0
                    + (state.hue / 360.0) * usable_grid_w,
                grid_bounds.y + 7.0
                    + (1.0 - state.value) * usable_grid_h,
            );
            let grid_handle = Rectangle {
                x: grid_center.x - 7.0,
                y: grid_center.y - 7.0,
                width: 14.0,
                height: 14.0,
            };
            let line_handle = Rectangle {
                x: line_bounds.x + 6.0
                    + state.saturation * usable_line_w
                    - 6.0,
                y: line_bounds.center_y() - 6.0,
                width: 12.0,
                height: 12.0,
            };

            renderer.with_layer(*viewport, |renderer| {
                renderer.fill_quad(
                    Quad {
                        bounds: grid_handle,
                        border: border::rounded(7.0)
                            .color(Color::BLACK)
                            .width(1.0),
                        shadow: iced::Shadow::default(),
                        snap: true,
                    },
                    Color::WHITE,
                );
                renderer.fill_quad(
                    Quad {
                        bounds: line_handle,
                        border: border::rounded(6.0)
                            .color(Color::BLACK)
                            .width(1.0),
                        shadow: iced::Shadow::default(),
                        snap: true,
                    },
                    Color::WHITE,
                );
            });
        },
    )
    .into()
}

pub fn color_picker<'a, Message: 'a>(
    color: Color,
    on_color: impl Fn(Color) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    column![
        row![
            bordered(preview(color)).width(FillPortion(2)),
            bordered(grid(
                Component::Saturation,
                Component::Value,
                color,
                on_color.clone(),
                HANDLE_RADIUS,
            ))
            .width(FillPortion(8))
        ]
        .spacing(4),
        bordered(slider(
            Component::Alpha,
            color,
            on_color.clone(),
            SLIDER_HEIGHT,
            HANDLE_RADIUS
        )),
        bordered(slider(
            Component::Hue,
            color,
            on_color,
            SLIDER_HEIGHT,
            HANDLE_RADIUS
        )),
    ]
    .spacing(4)
    .into()
}

fn bordered<'a, Message: 'a>(
    element: impl Into<Element<'a, Message>>,
) -> Container<'a, Message> {
    container(element)
        .padding(1)
        .style(|theme| container::Style {
            text_color: None,
            background: None,
            border: border::rounded(2)
                .width(1)
                .color(theme.styles().general.border),
            shadow: iced::Shadow::default(),
            snap: true,
        })
}

fn preview<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    decorate(Space::new().width(Fill).height(Fill))
        .draw(
            move |_state: &(),
                  _inner: &Element<'a, Message>,
                  _tree: &iced::advanced::widget::Tree,
                  renderer: &mut Renderer,
                  _theme: &Theme,
                  _style: &iced::advanced::renderer::Style,
                  layout: Layout,
                  _cursor: iced::advanced::mouse::Cursor,
                  _viewport: &iced::Rectangle| {
                renderer.fill_quad(
                    Quad {
                        bounds: layout.bounds(),
                        border: iced::Border::default(),
                        shadow: iced::Shadow::default(),
                        snap: true,
                    },
                    color,
                );
            },
        )
        .into()
}

#[derive(Debug, Clone, Copy)]
enum Component {
    Hue,
    Saturation,
    Value,
    Alpha,
}

#[derive(Debug, Clone, Copy)]
enum Direction {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy)]
struct Value {
    component: Component,
    direction: Direction,
}

impl Value {
    fn new(component: Component, direction: Direction) -> Self {
        Self {
            component,
            direction,
        }
    }

    fn color(self, mut hsva: Hsva, offset: f32) -> Hsva {
        let mut offset = offset.clamp(0.0, 1.0);

        if matches!(self.direction, Direction::Vertical) {
            offset = 1.0 - offset;
        }

        match self.component {
            Component::Hue => {
                // Prevent handle from overflowing back to left
                hsva.hue = if offset == 1.0 {
                    RgbHue::new(359.9999)
                } else {
                    RgbHue::new(offset * 360.0)
                };
            }
            Component::Saturation => {
                hsva.saturation = offset;
            }
            Component::Value => {
                hsva.value = offset;
            }
            Component::Alpha => {
                hsva.alpha = offset;
            }
        }

        hsva
    }

    fn offset(self, hsva: Hsva) -> f32 {
        let offset = match self.component {
            Component::Hue => hsva.hue.into_positive_degrees() / 360.0,
            Component::Saturation => hsva.saturation,
            Component::Value => hsva.value,
            Component::Alpha => hsva.alpha,
        };

        if matches!(self.direction, Direction::Vertical) {
            1.0 - offset
        } else {
            offset
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Picker {
    Slider(Value),
    LineSlider(Value),
    Grid { x: Value, y: Value },
}

#[derive(Debug, Default)]
struct PickerState {
    dragging: Option<Rectangle>,
    last_hsv: Option<(f32, f32, f32)>,
}

fn restore_hsva(
    mut hsva: Hsva,
    last_hsv: Option<(f32, f32, f32)>,
) -> Hsva {
    if let Some((hue, saturation, _value)) = last_hsv {
        if hsva.saturation <= 0.001 {
            hsva.hue = RgbHue::new(hue);
        }
        if hsva.value <= 0.001 {
            hsva.hue = RgbHue::new(hue);
            hsva.saturation = saturation;
        }
    }
    hsva
}

impl Picker {
    fn handle_from_color(
        &self,
        color: Hsva,
        bounds: Rectangle,
        radius: f32,
    ) -> Rectangle {
        let usable_w = (bounds.width - radius * 2.0).max(0.0);
        let usable_h = (bounds.height - radius * 2.0).max(0.0);

        match self {
            Picker::Slider(x) | Picker::LineSlider(x) => Rectangle {
                x: bounds.x + radius + x.offset(color) * usable_w - radius,
                y: bounds.center_y() - radius,
                width: radius * 2.0,
                height: radius * 2.0,
            },
            Picker::Grid { x, y } => Rectangle {
                x: bounds.x + radius + x.offset(color) * usable_w - radius,
                y: bounds.y + radius + y.offset(color) * usable_h - radius,
                width: radius * 2.0,
                height: radius * 2.0,
            },
        }
    }

    fn handle_from_cursor(
        &self,
        cursor: Point,
        bounds: Rectangle,
        radius: f32,
    ) -> Rectangle {
        let min_x = bounds.x + radius;
        let max_x = (bounds.x + bounds.width - radius).max(min_x);
        let min_y = bounds.y + radius;
        let max_y = (bounds.y + bounds.height - radius).max(min_y);

        match self {
            Picker::Slider(_) | Picker::LineSlider(_) => Rectangle {
                x: cursor.x.clamp(min_x, max_x) - radius,
                y: bounds.center_y() - radius,
                width: radius * 2.0,
                height: radius * 2.0,
            },
            Picker::Grid { .. } => Rectangle {
                x: cursor.x.clamp(min_x, max_x) - radius,
                y: cursor.y.clamp(min_y, max_y) - radius,
                width: radius * 2.0,
                height: radius * 2.0,
            },
        }
    }

    fn color_at_handle(
        &self,
        color: Hsva,
        handle: Rectangle,
        bounds: Rectangle,
        radius: f32,
    ) -> Hsva {
        let usable_w = (bounds.width - radius * 2.0).max(1.0);
        let usable_h = (bounds.height - radius * 2.0).max(1.0);

        match self {
            Picker::Slider(x) | Picker::LineSlider(x) => x.color(
                color,
                (handle.center_x() - bounds.x - radius) / usable_w,
            ),
            Picker::Grid { x, y } => x.color(
                y.color(
                    color,
                    (handle.center_y() - bounds.y - radius) / usable_h,
                ),
                (handle.center_x() - bounds.x - radius) / usable_w,
            ),
        }
    }

    fn with_cells(
        &self,
        color: Hsva,
        bounds: Rectangle,
        mut f: impl FnMut(usize, usize, Hsva),
    ) {
        match self {
            Picker::LineSlider(_) => {}
            Picker::Slider(x_value) => {
                let color = match x_value.component {
                    // Full S/V and cycle every hue
                    Component::Hue => Hsva::new_srgb(0.0, 1.0, 1.0, 1.0),
                    // Otherwise slide should change based on color
                    _ => color,
                };

                for x in 0..bounds.width.round() as usize {
                    let color = x_value.color(color, x as f32 / bounds.width);

                    (f)(x, 0, color);
                }
            }
            Picker::Grid {
                x: x_value,
                y: y_value,
            } => {
                let color = Hsva::new_srgb(color.hue, 1.0, 1.0, 1.0);

                for x in 0..bounds.width.round() as usize {
                    for y in 0..bounds.height.round() as usize {
                        let color = x_value.color(
                            y_value.color(color, y as f32 / bounds.height),
                            x as f32 / bounds.width,
                        );

                        (f)(x, y, color);
                    }
                }
            }
        }
    }
}

fn grid<'a, Message: 'a>(
    x: Component,
    y: Component,
    color: Color,
    on_color: impl Fn(Color) -> Message + Clone + 'a,
    handle_radius: f32,
) -> Element<'a, Message> {
    let x = Value::new(x, Direction::Horizontal);
    let y = Value::new(y, Direction::Vertical);

    picker(
        Picker::Grid { x, y },
        color,
        on_color,
        Fill,
        Fill,
        handle_radius,
    )
}

fn slider<'a, Message: 'a>(
    component: Component,
    color: Color,
    on_color: impl Fn(Color) -> Message + Clone + 'a,
    height: f32,
    handle_radius: f32,
) -> Element<'a, Message> {
    picker(
        Picker::Slider(Value::new(component, Direction::Horizontal)),
        color,
        on_color,
        Fill,
        height,
        handle_radius,
    )
}

fn picker<'a, Message: 'a>(
    picker: Picker,
    color: Color,
    on_color: impl Fn(Color) -> Message + Clone + 'a,
    width: impl Into<Length>,
    height: impl Into<Length>,
    handle_radius: f32,
) -> Element<'a, Message> {
    let base_color = data::appearance::theme::to_hsva(color);

    decorate(Space::new().width(width).height(height))
        .update(
            move |state: &mut PickerState,
                  _inner: &mut Element<'a, Message>,
                  _tree: &mut advanced::widget::Tree,
                  event: &iced::Event,
                  layout: advanced::Layout,
                  cursor: advanced::mouse::Cursor,
                  _renderer: &Renderer,
                  shell: &mut advanced::Shell<'_, Message>,
                  _viewport: &iced::Rectangle| {
                let bounds = layout.bounds();
                let current_color = restore_hsva(base_color, state.last_hsv);
                let handle = picker.handle_from_color(
                    current_color,
                    bounds,
                    handle_radius,
                );

                match event {
                    iced::Event::Mouse(mouse::Event::ButtonPressed {
                        button: mouse::Button::Left,
                        ..
                    })
                    | iced::Event::Touch(touch::Event::FingerPressed {
                        ..
                    }) if state.dragging.is_none() => {
                        if cursor.is_over(handle) {
                            state.last_hsv = Some((
                                current_color.hue.into_positive_degrees(),
                                current_color.saturation,
                                current_color.value,
                            ));
                            state.dragging = Some(handle);
                        } else if let Some(position) =
                            cursor.position_over(bounds)
                        {
                            let new_handle = picker.handle_from_cursor(
                                position,
                                bounds,
                                handle_radius,
                            );
                            let new_color = picker.color_at_handle(
                                current_color,
                                new_handle,
                                bounds,
                                handle_radius,
                            );
                            state.last_hsv = Some((
                                new_color.hue.into_positive_degrees(),
                                new_color.saturation,
                                new_color.value,
                            ));

                            shell.publish((on_color)(
                                data::appearance::theme::from_hsva(
                                    new_color,
                                ),
                            ));

                            state.dragging = Some(new_handle);
                        }
                    }
                    iced::Event::Mouse(mouse::Event::ButtonReleased(
                        mouse::Button::Left,
                    ))
                    | iced::Event::Touch(touch::Event::FingerLost { .. })
                        if state.dragging.is_some() =>
                    {
                        if let Some(last_handle) = state.dragging.take() {
                            let new_color = picker.color_at_handle(
                                current_color,
                                last_handle,
                                bounds,
                                handle_radius,
                            );
                            state.last_hsv = Some((
                                new_color.hue.into_positive_degrees(),
                                new_color.saturation,
                                new_color.value,
                            ));

                            shell.publish((on_color)(
                                data::appearance::theme::from_hsva(
                                    new_color,
                                ),
                            ));
                        }
                    }
                    iced::Event::Mouse(mouse::Event::CursorMoved {
                        position,
                    })
                    | iced::Event::Touch(touch::Event::FingerMoved {
                        position,
                        ..
                    }) if state.dragging.is_some() => {
                        let min_x = bounds.x + handle_radius;
                        let max_x = (bounds.x + bounds.width - handle_radius)
                            .max(min_x);
                        let min_y = bounds.y + handle_radius;
                        let max_y = (bounds.y + bounds.height - handle_radius)
                            .max(min_y);

                        if let Some(last_handle) = state.dragging.as_mut() {
                            match picker {
                                Picker::Slider(_) | Picker::LineSlider(_) => {
                                    last_handle.x =
                                        position.x.clamp(min_x, max_x)
                                            - handle_radius;
                                }
                                Picker::Grid { .. } => {
                                    last_handle.x =
                                        position.x.clamp(min_x, max_x)
                                            - handle_radius;
                                    last_handle.y =
                                        position.y.clamp(min_y, max_y)
                                            - handle_radius;
                                }
                            }
                        }

                        if let Some(last_handle) = state.dragging {
                            let new_color = picker.color_at_handle(
                                current_color,
                                last_handle,
                                bounds,
                                handle_radius,
                            );
                            state.last_hsv = Some((
                                new_color.hue.into_positive_degrees(),
                                new_color.saturation,
                                new_color.value,
                            ));

                            shell.publish((on_color)(
                                data::appearance::theme::from_hsva(
                                    new_color,
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            },
        )
        .draw(
            move |state: &PickerState,
                  _inner: &Element<'a, Message>,
                  _tree: &iced::advanced::widget::Tree,
                  renderer: &mut Renderer,
                  _theme: &Theme,
                  _style: &iced::advanced::renderer::Style,
                  layout: Layout,
                  _cursor: iced::advanced::mouse::Cursor,
                  viewport: &iced::Rectangle| {
                let bounds = layout.bounds();
                let color = restore_hsva(base_color, state.last_hsv);
                let handle =
                    picker.handle_from_color(color, bounds, handle_radius);

                // Draw checkerboard for alpha slider
                if matches!(
                    picker,
                    Picker::Slider(Value {
                        component: Component::Alpha,
                        ..
                    })
                ) {
                    const WIDTH: f32 = 5.0;
                    const HEIGHT: f32 = 5.0;
                    const COLOR_EVEN: Color =
                        Color::from_rgb(0.9803, 0.9882, 0.9922);
                    const COLOR_ODD: Color =
                        Color::from_rgb(0.7529, 0.7725, 0.8);

                    let num_rows = (bounds.height / HEIGHT) as usize + 1;
                    let num_columns = (bounds.width / WIDTH) as usize + 1;

                    for row in 0..num_rows {
                        for col in 0..num_columns {
                            let x = col as f32 * WIDTH;
                            let y = row as f32 * HEIGHT;
                            let width = (bounds.width - x).min(WIDTH);
                            let height = (bounds.height - y).min(HEIGHT);
                            let top_left =
                                bounds.position() + Vector::new(x, y);
                            let color = if (row + col).is_multiple_of(2) {
                                COLOR_EVEN
                            } else {
                                COLOR_ODD
                            };

                            renderer.fill_quad(
                                Quad {
                                    bounds: Rectangle::new(
                                        top_left,
                                        Size::new(width, height),
                                    ),
                                    border: iced::Border::default(),
                                    shadow: iced::Shadow::default(),
                                    snap: true,
                                },
                                color,
                            );
                        }
                    }
                }

                if matches!(picker, Picker::LineSlider(_)) {
                    renderer.fill_quad(
                        Quad {
                            bounds: Rectangle {
                                x: bounds.x,
                                y: bounds.center_y() - 0.75,
                                width: bounds.width,
                                height: 1.5,
                            },
                            border: iced::Border::default(),
                            shadow: iced::Shadow::default(),
                            snap: true,
                        },
                        Color::WHITE,
                    );
                }

                let cell_height = match picker {
                    Picker::Slider(_) | Picker::LineSlider(_) => bounds.height,
                    Picker::Grid { .. } => 1.0,
                };

                picker.with_cells(color, bounds, |x, y, color| {
                    renderer.fill_quad(
                        Quad {
                            bounds: Rectangle {
                                x: bounds.x + x as f32,
                                y: bounds.y + y as f32,
                                width: 1.0,
                                height: cell_height,
                            },
                            border: iced::Border::default(),
                            shadow: iced::Shadow::default(),
                            snap: true,
                        },
                        data::appearance::theme::from_hsva(color),
                    );
                });

                renderer.with_layer(*viewport, |renderer| {
                    renderer.fill_quad(
                        Quad {
                            bounds: handle,
                            border: border::rounded(handle.width / 2.0)
                                .color(Color::BLACK)
                                .width(1.0),
                            shadow: iced::Shadow::default(),
                            snap: true,
                        },
                        Color::WHITE,
                    );
                });
            },
        )
        .into()
}
