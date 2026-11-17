//! Bounded PCML schema, native values, pure request planning and atomic reply interpretation; no I/O.
//! Grammar facts: 20261116-native-hostserver-program research F12/F14, child04 D1/D2.
mod parse;
pub use parse::{
    DataType, Dimension, ElementKind, OffsetFrom, PassBy, PcmlNode, PcmlSchema, ReturnValue, Trim,
    Usage, Version,
};

mod compile;
pub use compile::{
    ArrayDimensions, Binding, Children, CompiledNode, CompiledProgram, CompiledSchema,
    CompiledTarget, Dependency, DimensionKind, OriginBinding, TargetKind, TargetLibrary, Vrm,
    VrmRange,
};

mod float_init;
mod value;
pub use value::{InputKind, InputNode, InputNodes, InputValue, InputValues, ScalarCodec};

mod layout;
pub use layout::{
    ArgumentLayout, InputInteger, InputIntegers, PcmlReplyKind, PcmlReplyPlan, PreparedPcml,
    prepare,
};

pub use layout::{PcmlRawReply, PcmlReply};
pub use value::{OutputKind, OutputNode, OutputNodes, OutputValues};
