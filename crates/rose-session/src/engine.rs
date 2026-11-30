//! PLACEHOLDER: replaced by the session engine implementation.

use rose_proto::ModelSpec;

use crate::{Link, SessionHandle};

pub(crate) fn spawn(_model: &'static ModelSpec, _link: Link) -> SessionHandle {
    unimplemented!("session engine not written yet")
}
