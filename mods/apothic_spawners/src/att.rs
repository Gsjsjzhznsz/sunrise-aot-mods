//! The mod's attachments: each is declared once in `register` (`Registrar::register_attachment_type`) and used
//! through the key Sunrise issues, kept here.

use mod_api::*;
use std::sync::OnceLock;

/// One attachment: how to declare it, and its key once registered.
pub(crate) struct Att<T: 'static> {
    make: fn() -> AttachmentDescriptor<T>,
    key: OnceLock<AttachmentKey<T>>,
}

impl<T: Clone + Send + Sync + 'static> Att<T> {
    pub(crate) const fn new(make: fn() -> AttachmentDescriptor<T>) -> Self {
        Self { make, key: OnceLock::new() }
    }

    /// Declares it (from `register`). A refusal is logged and leaves the attachment unused.
    pub(crate) fn register(&self, r: &mut dyn Registrar) {
        match r.register_attachment_type((self.make)()) {
            Ok(key) => {
                let _ = self.key.set(key);
            }
            Err(e) => eprintln!("[apothic_spawners] attachment refused: {e}"),
        }
    }

    pub(crate) fn key(&self) -> Option<&AttachmentKey<T>> {
        self.key.get()
    }

    /// The holder's value, if it has one (no default is inserted).
    pub(crate) fn get_existing(&self, host: &mut dyn Host, holder: Holder) -> Option<T> {
        self.key.get()?.get_existing(host, holder, |v| v.cloned()).ok().flatten()
    }

    pub(crate) fn set(&self, host: &mut dyn Host, holder: Holder, value: T) -> bool {
        self.key.get().is_some_and(|k| k.set(host, holder, value).is_ok())
    }

    pub(crate) fn remove(&self, host: &mut dyn Host, holder: Holder) {
        if let Some(k) = self.key.get() {
            let _ = k.remove(host, holder);
        }
    }
}
