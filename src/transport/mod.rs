pub mod rfcomm;
pub mod simulator;

use thiserror::Error;

use crate::protocol::gaia::{GaiaFrame, ProtocolError};

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),

    #[error("invalid Bluetooth MAC address: {0}")]
    InvalidMac(String),

    #[error("no Sennheiser GAIA RFCOMM channel responded on {mac}")]
    NoGaiaChannel { mac: String },

    #[error("response timed out for command 0x{0:04X}")]
    Timeout(u16),

    #[error("not connected to any headset")]
    Disconnected,
}

/// Discovered Bluetooth device from the local BlueZ stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredDevice {
    pub mac: String,
    pub name: String,
    pub connected: bool,
    pub is_likely_sennheiser: bool,
}

/// Abstract bidirectional GAIA v3 transport (real Bluetooth RFCOMM or in-memory simulator).
pub trait GaiaTransport: Send {
    fn exchange(
        &mut self,
        vendor: u16,
        command: u16,
        payload: &[u8],
    ) -> Result<GaiaFrame, TransportError>;

    fn description(&self) -> String;
    fn is_simulated(&self) -> bool;
}
