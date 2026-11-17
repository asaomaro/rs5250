//! Bounded PCML schema over the common XML owner; no reference resolution, layout or execution.
//! Grammar facts: 20261116-native-hostserver-program research F12/F14, child04 D1/D2.
mod parse;
pub use parse::{
    DataType, Dimension, ElementKind, OffsetFrom, PassBy, PcmlNode, PcmlSchema, ReturnValue, Trim,
    Usage, Version,
};
