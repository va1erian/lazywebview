#![cfg(windows)]

//! `win32ui-webview` — lazywebview hosted in a
//! [win32ui](https://github.com/va1erian/win32ui) custom widget.

pub mod decode;
pub mod families;
pub mod fonts;
pub mod headless;
pub mod images;
pub mod limits;
pub mod paint;
pub mod selection;
pub mod text;
pub mod url;
pub mod view;
pub mod widget;
pub(crate) mod worker;

pub use crate::decode::write_png;
pub use crate::images::ImageFetcher;
pub use crate::text::DirectWriteHost;
pub use crate::view::WebView;
pub use crate::widget::{FrameStats, WebViewEvent};
