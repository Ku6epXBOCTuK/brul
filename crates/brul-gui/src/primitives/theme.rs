use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThemeIndex(u8);

impl ThemeIndex {
    pub const fn new(index: u8) -> Self {
        Self(index)
    }

    pub const fn get(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Debug)]
pub struct ThemeChannel {
    inner: Rc<RefCell<ThemeChannelInner>>,
}

#[derive(Clone, Copy, Debug)]
struct ThemeChannelInner {
    current: ThemeIndex,
    pending: Option<ThemeIndex>,
}

impl ThemeChannel {
    pub fn new(default: impl Into<ThemeIndex>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(ThemeChannelInner {
                current: default.into(),
                pending: None,
            })),
        }
    }

    pub fn set(&self, theme: impl Into<ThemeIndex>) {
        let theme = theme.into();
        let mut inner = self.inner.borrow_mut();
        inner.current = theme;
        inner.pending = Some(theme);
    }

    pub fn current(&self) -> ThemeIndex {
        self.inner.borrow().current
    }

    pub fn take_change(&self) -> Option<ThemeIndex> {
        self.inner.borrow_mut().pending.take()
    }
}

pub struct ThemeSwitch<T> {
    channel: ThemeChannel,
    marker: PhantomData<fn(T)>,
}

impl<T: Into<ThemeIndex>> ThemeSwitch<T> {
    pub fn new(default: T) -> Self {
        Self {
            channel: ThemeChannel::new(default),
            marker: PhantomData,
        }
    }

    pub fn set(&self, theme: T) {
        self.channel.set(theme);
    }

    pub fn into_channel(self) -> ThemeChannel {
        self.channel
    }
}

impl<T> Clone for ThemeSwitch<T> {
    fn clone(&self) -> Self {
        Self {
            channel: self.channel.clone(),
            marker: PhantomData,
        }
    }
}
