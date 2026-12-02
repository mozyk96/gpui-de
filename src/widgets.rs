//! Controls and layouts built on the same GPUI types as the fluent element API.
//!
//! Widgets reuse GPUI-CE Kit's implementations. Use their builders for
//! component-specific options, [`crate::gpui::Styled`] where implemented for
//! local styling, and [`crate::theme`] for application-wide colors. Surround
//! widgets with ordinary GPUI elements to compose your own layouts.
//!
//! ```no_run
//! use gpui_de::prelude::*;
//! use gpui_de::widgets::button::{Button, ButtonVariants};
//!
//! fn toolbar() -> Div {
//!     h_flex().gap_2().child(Button::new("save").primary().label("Save"))
//! }
//! ```
//!
//! No icon source is installed by default. For controls that use icon paths
//! (such as a checkbox check mark), supply the required assets through
//! `Application::with_assets`. An application can also pass SVG data directly
//! to [`Icon::data`] wherever a widget accepts an `Icon`.

pub use gpui_kit::component::{
    Disableable, Icon, Sizable, StyledExt, VirtualList, VirtualListScrollHandle, WindowExt, h_flex,
    h_resizable, h_virtual_list, v_flex, v_resizable, v_virtual_list,
};
pub use gpui_kit::component::{
    accordion, alert, attachment, avatar, badge, breadcrumb, bubble, button, calendar, carousel,
    chart, checkbox, clipboard, collapsible, color_picker, combobox, command, date_picker,
    description_list, dialog, dock, empty, form, group_box, hover_card, input, kbd, label, link,
    list, marker, menu, message, message_scroller, native_menu, notification, pagination, plot,
    popover, progress, questionnaire, radio, rating, resizable, scroll, searchable_list, select,
    separator, setting, sheet, shimmer, sidebar, skeleton, slider, spinner, status_bar, stepper,
    switch, tab, table, tag, text, time_field, toolbar, tooltip, tree,
};
