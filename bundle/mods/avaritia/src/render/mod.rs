//! alpha.4 rendering subsystem:
//! - `universium`: ported GTNHLib `universium` GLSL 330 core shader + world `RenderPipeline`
//!   (drawn on dropped cosmic items in `submit_custom_geometry`);
//! - `halo`: `FancyHaloRenderer` (`IHaloRenderItem`) special item renderer for GUI halo + pulse;
//! - `armor`: `ModelArmorInfinity` + `ModelRendererWing` posed player layer, animated cosmic
//!   overlay, pulsing gems, full-set rainbow eyes, and flying wings.

pub(crate) mod armor;
pub(crate) mod halo;
pub(crate) mod universium;
