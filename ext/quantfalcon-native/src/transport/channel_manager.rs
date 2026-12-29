// SPDX-License-Identifier: GPL-3.0-only
//! Thread-safe lifetime and lookup of channels by their application keys.

use super::callback::ChannelCallback;
use super::channel::{Channel, ChannelKey};
use super::error::TransportError;
use super::tcp::TcpOptions;
use std::collections::{HashMap, hash_map::Entry};
use std::sync::{Arc, RwLock};

#[derive(Default)]
struct Registry {
    channels: HashMap<ChannelKey, Arc<Channel>>,
    stopped: bool,
}

pub struct ChannelManager {
    registry: RwLock<Registry>,
    callback: Arc<dyn ChannelCallback>,
}

impl ChannelManager {
    pub fn new(callback: Arc<dyn ChannelCallback>) -> Self {
        Self {
            registry: RwLock::new(Registry::default()),
            callback,
        }
    }

    pub fn create(
        &self,
        key: ChannelKey,
        subconnections: u16,
        options: TcpOptions,
    ) -> Result<Arc<Channel>, TransportError> {
        if subconnections == 0 {
            return Err(TransportError::InvalidState(
                "channel needs at least one subconnection",
            ));
        }
        let mut registry = self.registry.write().unwrap();
        if registry.stopped {
            return Err(TransportError::InvalidState("channel manager shut down"));
        }
        match registry.channels.entry(key) {
            Entry::Occupied(_) => Err(TransportError::ChannelExists(key.0)),
            Entry::Vacant(entry) => Ok(Arc::clone(entry.insert(Arc::new(Channel::new(
                key,
                subconnections,
                options,
                &self.callback,
            ))))),
        }
    }

    pub fn get(&self, key: ChannelKey) -> Option<Arc<Channel>> {
        self.registry.read().unwrap().channels.get(&key).cloned()
    }

    /// Stops the channel but keeps its key registered until `destroy`.
    pub fn close(&self, key: ChannelKey) -> Result<(), TransportError> {
        let registry = self.registry.read().unwrap();
        let channel = registry
            .channels
            .get(&key)
            .ok_or(TransportError::ChannelNotFound(key.0))?;
        channel.close();
        Ok(())
    }

    /// Closes even if another caller still owns an Arc, then releases the key.
    pub fn destroy(&self, key: ChannelKey) -> Result<(), TransportError> {
        let mut registry = self.registry.write().unwrap();
        let channel = registry
            .channels
            .remove(&key)
            .ok_or(TransportError::ChannelNotFound(key.0))?;
        channel.close();
        Ok(())
    }

    pub fn shutdown(&self) {
        let mut registry = self.registry.write().unwrap();
        registry.stopped = true;
        for (_, channel) in registry.channels.drain() {
            channel.close();
        }
    }
}

impl Drop for ChannelManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}
