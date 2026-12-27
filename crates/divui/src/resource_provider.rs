//! Call an application's resource provider outside the registry borrow.

use crate::{Document, Error};

pub(crate) enum ResourceLookup {
    Provided(Vec<u8>),
    NotProvided,
    Failed,
}

impl Document {
    pub(crate) fn lookup_resource(&self, source: &str) -> Result<ResourceLookup, Error> {
        let provider = self
            .inner
            .resource_provider
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?
            .clone();
        let Some(provider) = provider else {
            return Ok(ResourceLookup::NotProvided);
        };
        Ok(
            match crate::context::run_callback(
                self,
                || "a resource provider".into(),
                || provider(source),
            ) {
                Some(Some(bytes)) => ResourceLookup::Provided(bytes),
                Some(None) => ResourceLookup::NotProvided,
                None => ResourceLookup::Failed,
            },
        )
    }
}
