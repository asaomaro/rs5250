//! Original anchor: packages/tn5250/src/session/aid-keys.ts::aidCodeOf/aidKeyForCode.
//! Closed public AID names and byte mappings from saved vocabulary contracts.
//! Header-only request keys deliberately have no AID byte.
use crate::protocol::constants::aid;

macro_rules! aid_keys {
    ($($variant:ident=>$name:literal=>$code:expr),+$(,)?)=>{
        /// Complete application key vocabulary; unknown names cannot become arbitrary wire codes.
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
        pub enum AidKey { $($variant),+ }
        impl AidKey {
            /// All 37 names, including three header-only request keys.
            pub const ALL:[Self;37]=[$(Self::$variant),+];
            /// Accept exact public names only.
            pub fn parse(value:&str)->Option<Self> {match value {$($name=>Some(Self::$variant),)+_=>None}}
            /// Return the original public spelling without allocating.
            pub const fn as_str(self)->&'static str {match self {$(Self::$variant=>$name),+}}
            /// Return no byte for a header-only request.
            pub const fn code(self)->Option<u8> {match self {$(Self::$variant=>$code),+}}
        }
    };
}
aid_keys! {
    Enter=>"Enter"=>Some(aid::ENTER),
    F1=>"F1"=>Some(aid::F1),
    F2=>"F2"=>Some(aid::F2),
    F3=>"F3"=>Some(aid::F3),
    F4=>"F4"=>Some(aid::F4),
    F5=>"F5"=>Some(aid::F5),
    F6=>"F6"=>Some(aid::F6),
    F7=>"F7"=>Some(aid::F7),
    F8=>"F8"=>Some(aid::F8),
    F9=>"F9"=>Some(aid::F9),
    F10=>"F10"=>Some(aid::F10),
    F11=>"F11"=>Some(aid::F11),
    F12=>"F12"=>Some(aid::F12),
    F13=>"F13"=>Some(aid::F13),
    F14=>"F14"=>Some(aid::F14),
    F15=>"F15"=>Some(aid::F15),
    F16=>"F16"=>Some(aid::F16),
    F17=>"F17"=>Some(aid::F17),
    F18=>"F18"=>Some(aid::F18),
    F19=>"F19"=>Some(aid::F19),
    F20=>"F20"=>Some(aid::F20),
    F21=>"F21"=>Some(aid::F21),
    F22=>"F22"=>Some(aid::F22),
    F23=>"F23"=>Some(aid::F23),
    F24=>"F24"=>Some(aid::F24),
    PageUp=>"PageUp"=>Some(aid::PAGE_UP),
    PageDown=>"PageDown"=>Some(aid::PAGE_DOWN),
    Clear=>"Clear"=>Some(aid::CLEAR),
    Help=>"Help"=>Some(aid::HELP),
    Print=>"Print"=>Some(aid::PRINT),
    RecordBackspace=>"RecordBackspace"=>Some(aid::RECORD_BACKSPACE),
    PA1=>"PA1"=>Some(aid::PA1),
    PA2=>"PA2"=>Some(aid::PA2),
    PA3=>"PA3"=>Some(aid::PA3),
    SysReq=>"SysReq"=>None,
    Attn=>"Attn"=>None,
    TestRequest=>"TestRequest"=>None,
}

/// Resolve a typed public key to its direct AID byte.
pub const fn aid_code_of(key: AidKey) -> Option<u8> {
    key.code()
}
/// Unknown bytes remain unknown; header-only requests cannot be resolved from an AID byte.
pub fn aid_key_for_code(code: u8) -> Option<AidKey> {
    AidKey::ALL.into_iter().find(|key| key.code() == Some(code))
}
