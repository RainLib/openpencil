//! Retained renderer state shared by an opted-in frame and its Pen ports.
//! Neither this state nor the program caches own a frame surface or image.

use super::{frame_pen_sdf::PenSdfEffects, NativeBackend};
use std::{
    cell::{RefCell, RefMut},
    ops::{Deref, DerefMut},
    rc::Rc,
};

/// Thread-local renderer for the desktop's context-owned frames. The host
/// uses the same backend for image installs and all paints between frames.
pub struct NativeFrameResources {
    pub(super) backend: RefCell<NativeBackend>,
    pub(super) pen_sdf_effects: RefCell<PenSdfEffects>,
}

impl NativeFrameResources {
    pub fn new(backend: NativeBackend) -> Rc<Self> {
        Rc::new(Self {
            backend: RefCell::new(backend),
            pen_sdf_effects: RefCell::new(PenSdfEffects::default()),
        })
    }

    /// For desktop updates outside a paint (DPI changes and image installs).
    pub fn backend_mut(&self) -> RefMut<'_, NativeBackend> {
        self.backend.borrow_mut()
    }
}

pub(super) enum FrameRenderer<'a> {
    Borrowed(&'a mut NativeBackend),
    Shared(&'a Rc<NativeFrameResources>),
}

impl FrameRenderer<'_> {
    pub(super) fn child(&mut self) -> FrameRenderer<'_> {
        match self {
            Self::Borrowed(backend) => FrameRenderer::Borrowed(backend),
            Self::Shared(resources) => FrameRenderer::Shared(resources),
        }
    }

    pub(super) fn read<R>(&self, f: impl FnOnce(&NativeBackend) -> R) -> R {
        match self {
            Self::Borrowed(backend) => f(backend),
            Self::Shared(resources) => f(&resources.backend.borrow()),
        }
    }

    // The lease lasts only for an individual primitive, never a widget or
    // compositing callback. Those callbacks may enter the generated port.
    pub(super) fn rw(&mut self) -> BackendMut<'_> {
        match self {
            Self::Borrowed(backend) => BackendMut::Borrowed(backend),
            Self::Shared(resources) => BackendMut::Shared(resources.backend_mut()),
        }
    }
}

pub(super) enum BackendMut<'a> {
    Borrowed(&'a mut NativeBackend),
    Shared(RefMut<'a, NativeBackend>),
}

impl Deref for BackendMut<'_> {
    type Target = NativeBackend;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Borrowed(backend) => backend,
            Self::Shared(backend) => backend,
        }
    }
}

impl DerefMut for BackendMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Borrowed(backend) => backend,
            Self::Shared(backend) => backend,
        }
    }
}
