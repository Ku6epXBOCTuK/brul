use std::sync::Arc;

use brul_window::PlatformBackendFactory;

#[cfg(not(windows))]
pub use unsupported::UnsupportedFactory as BackendFactory;
#[cfg(windows)]
pub use wry_backend::WryFactory as BackendFactory;

pub fn factory() -> Arc<dyn PlatformBackendFactory> {
    Arc::new(BackendFactory)
}

#[cfg(windows)]
mod wry_backend {
    use std::collections::HashMap;
    use std::sync::Arc;

    use brul_gui::PlatformViewId;
    use brul_window::{
        PlatformBackendFactory, PlatformError, PlatformMessageHandler, PlatformResult,
        PlatformViewBounds, PlatformViewDriver, PlatformViewTarget, PlatformWindow,
        StatefulPlatformBackend,
    };
    use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use wry::{Rect, Result as WryResult, WebView, WebViewBuilder};

    pub struct WryFactory;

    impl PlatformBackendFactory for WryFactory {
        fn create(
            &self,
            window: &PlatformWindow<'_>,
            messages: PlatformMessageHandler,
        ) -> PlatformResult<Box<dyn brul_window::PlatformViewBackend>> {
            Ok(Box::new(StatefulPlatformBackend::new(WryDriver {
                raw: window.handle().as_raw(),
                views: HashMap::new(),
                messages,
            })))
        }
    }

    struct WryDriver {
        raw: RawWindowHandle,
        views: HashMap<PlatformViewId, WebView>,
        messages: PlatformMessageHandler,
    }

    impl HasWindowHandle for WryDriver {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // NOTE: TreeApp drops this backend before the window it borrows
            Ok(unsafe { WindowHandle::borrow_raw(self.raw) })
        }
    }

    impl WryDriver {
        fn view(&self, id: PlatformViewId) -> Result<&WebView, PlatformError> {
            self.views.get(&id).ok_or(PlatformError::Missing(id))
        }
    }

    fn op<T>(operation: &'static str, result: WryResult<T>) -> Result<T, PlatformError> {
        result.map_err(|error| PlatformError::webview(operation, error))
    }

    impl PlatformViewDriver for WryDriver {
        fn create(&mut self, target: &PlatformViewTarget<'_>, _: f64) -> PlatformResult {
            let id = target.id;
            let messages = Arc::clone(&self.messages);
            let webview = WebViewBuilder::new()
                .with_url(target.source)
                .with_bounds(rect(target.bounds))
                .with_ipc_handler(move |request| messages(id, request.body().to_owned()))
                .build_as_child(self);
            self.views.insert(id, op("create", webview)?);
            Ok(())
        }

        fn set_bounds(
            &mut self,
            id: PlatformViewId,
            bounds: PlatformViewBounds,
            _: f64,
        ) -> PlatformResult {
            op("bounds", self.view(id)?.set_bounds(rect(bounds)))
        }

        fn set_source(&mut self, id: PlatformViewId, source: &str) -> PlatformResult {
            op("navigate", self.view(id)?.load_url(source))
        }

        fn set_visible(&mut self, id: PlatformViewId, visible: bool) -> PlatformResult {
            op("visibility", self.view(id)?.set_visible(visible))
        }

        fn focus(&mut self, id: PlatformViewId) -> PlatformResult {
            op("focus", self.view(id)?.focus())
        }

        fn blur(&mut self) -> PlatformResult {
            let mut failure = None;
            for webview in self.views.values() {
                if let Err(source) = webview.focus_parent()
                    && failure.is_none()
                {
                    failure = Some(PlatformError::webview("blur", source));
                }
            }
            failure.map_or(Ok(()), Err)
        }

        fn remove(&mut self, id: PlatformViewId) -> PlatformResult {
            self.views.remove(&id);
            Ok(())
        }
    }

    fn rect(bounds: PlatformViewBounds) -> Rect {
        Rect {
            position: PhysicalPosition::new(bounds.x, bounds.y).into(),
            size: PhysicalSize::new(bounds.width, bounds.height).into(),
        }
    }
}

#[cfg(not(windows))]
mod unsupported {
    use brul_window::{
        PlatformBackendFactory, PlatformError, PlatformMessageHandler, PlatformResult,
        PlatformViewBackend, PlatformWindow,
    };
    use thiserror::Error;

    pub struct UnsupportedFactory;

    #[derive(Debug, Error)]
    #[error("WebView platform views are supported only on Windows")]
    struct UnsupportedPlatformView;

    impl PlatformBackendFactory for UnsupportedFactory {
        fn create(
            &self,
            _: &PlatformWindow<'_>,
            _: PlatformMessageHandler,
        ) -> PlatformResult<Box<dyn PlatformViewBackend>> {
            Err(PlatformError::op("factory", UnsupportedPlatformView))
        }
    }
}
