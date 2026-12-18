//! Window icons matching winit's `Icon` API.

use std::fmt;
use std::io;
use std::sync::Arc;

#[derive(Debug)]
/// An error produced when using [`Icon::from_rgba`] with invalid arguments.
pub enum BadIcon {
    ByteCountNotDivisibleBy4 { byte_count: usize },
    DimensionsVsPixelCount { width: u32, height: u32, width_x_height: usize, pixel_count: usize },
    OsError(io::Error),
}

impl fmt::Display for BadIcon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ByteCountNotDivisibleBy4 { byte_count } => write!(
                f,
                "The length of the `rgba` argument ({byte_count:?}) isn't divisible by 4, making it impossible to interpret as 32bpp RGBA pixels."
            ),
            Self::DimensionsVsPixelCount { width, height, width_x_height, pixel_count } => write!(
                f,
                "The specified dimensions ({width:?}x{height:?}) don't match the number of pixels supplied by the `rgba` argument ({pixel_count:?}). For those dimensions, the expected pixel count is {width_x_height:?}."
            ),
            Self::OsError(error) => write!(f, "OS error when instantiating the icon: {error:?}"),
        }
    }
}

impl std::error::Error for BadIcon {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IconData {
    pub(crate) rgba: Vec<u8>,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// An icon used for the window titlebar, taskbar, etc.
#[derive(Clone)]
pub struct Icon {
    pub(crate) inner: Arc<IconData>,
}

impl fmt::Debug for Icon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Icon")
            .field("width", &self.inner.width)
            .field("height", &self.inner.height)
            .finish_non_exhaustive()
    }
}

impl Icon {
    /// Creates an icon from 32bpp RGBA data.
    pub fn from_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Self, BadIcon> {
        if rgba.len() % 4 != 0 {
            return Err(BadIcon::ByteCountNotDivisibleBy4 { byte_count: rgba.len() });
        }
        let pixel_count = rgba.len() / 4;
        let expected = (width as u64).saturating_mul(height as u64);
        if expected != pixel_count as u64 {
            return Err(BadIcon::DimensionsVsPixelCount {
                width,
                height,
                width_x_height: expected as usize,
                pixel_count,
            });
        }
        Ok(Self {
            inner: Arc::new(IconData { rgba, width, height }),
        })
    }
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for Icon {}
