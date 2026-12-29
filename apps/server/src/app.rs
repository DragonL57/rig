//! What rig is to the world outside it: the name its files are kept under and a host is told.

use provider_kit::App;

/// Who calls the providers: attribution, the sign-in pages, the folder sign-ins are saved in.
pub(crate) const APP: App = App {
    name: "rig",
    slug: "rig",
    version: env!("CARGO_PKG_VERSION"),
    site: "https://github.com/DragonL57/rig",
};
