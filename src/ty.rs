#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Error,
    Never,
    Unit,
    Bool,
    Int(IntTy),
    Array(ArrayTy),
    Slice(SliceTy),
    Ptr(PtrTy),
    Fun(FunTy),
}
impl Ty {
    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error)
    }
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Never)
    }
    pub fn is_unit(&self) -> bool {
        matches!(self, Self::Unit)
    }
    pub fn is_int(&self) -> bool {
        matches!(self, Self::Int(_))
    }
    pub fn as_int(&self) -> IntTy {
        match self {
            Self::Int(ty) => *ty,
            _ => panic!(),
        }
    }
    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }
    pub fn as_array(&self) -> &ArrayTy {
        match self {
            Self::Array(array) => array,
            _ => panic!(),
        }
    }
    pub fn is_slice(&self) -> bool {
        matches!(self, Self::Slice(_))
    }
    pub fn as_slice(&self) -> &SliceTy {
        match self {
            Self::Slice(slice) => slice,
            _ => panic!(),
        }
    }
    pub fn is_ptr(&self) -> bool {
        matches!(self, Self::Ptr(_))
    }
    pub fn as_ptr(&self) -> &PtrTy {
        match self {
            Self::Ptr(ty) => ty,
            _ => panic!(),
        }
    }
    pub fn is_fun(&self) -> bool {
        matches!(self, Self::Fun(_))
    }
    pub fn as_fun(&self) -> &FunTy {
        match self {
            Self::Fun(fun) => fun,
            _ => panic!(),
        }
    }

    pub fn quiets_errs(&self) -> bool {
        self.is_error() || self.is_never()
    }

    pub fn has_size(&self) -> bool {
        match self {
            Self::Slice(_) => false,
            _ => true,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntTy {
    pub signed: bool,
    pub kind: IntKind,
}
impl IntTy {
    pub fn fits_literal(self, value: i128) -> bool {
        let range = match self {
            Self::U8 => (u8::MIN as i128)..=(u8::MAX as i128),
            Self::U16 => (u16::MIN as i128)..=(u16::MAX as i128),
            Self::U32 => (u32::MIN as i128)..=(u32::MAX as i128),
            Self::U64 => (u64::MIN as i128)..=(u64::MAX as i128),
            Self::USIZE => (u16::MIN as i128)..=(u16::MAX as i128),
            Self::UPTR => (u16::MIN as i128)..=(u16::MAX as i128),
            Self::I8 => (i8::MIN as i128)..=(i8::MAX as i128),
            Self::I16 => (i16::MIN as i128)..=(i16::MAX as i128),
            Self::I32 => (i32::MIN as i128)..=(i32::MAX as i128),
            Self::I64 => (i64::MIN as i128)..=(i64::MAX as i128),
            Self::ISIZE => (i16::MIN as i128)..=(i16::MAX as i128),
            Self::IPTR => (i16::MIN as i128)..=(i16::MAX as i128),
        };

        range.contains(&value)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::USIZE => "usize",
            Self::UPTR => "uptr",
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::ISIZE => "isize",
            Self::IPTR => "iptr",
        }
    }

    pub const U8: Self = Self {
        signed: false,
        kind: IntKind::Regular(RegularInt::Byte),
    };
    pub const U16: Self = Self {
        signed: false,
        kind: IntKind::Regular(RegularInt::Short),
    };
    pub const U32: Self = Self {
        signed: false,
        kind: IntKind::Regular(RegularInt::Word),
    };
    pub const U64: Self = Self {
        signed: false,
        kind: IntKind::Regular(RegularInt::Long),
    };
    pub const USIZE: Self = Self {
        signed: false,
        kind: IntKind::Special(SpecialInt::Size),
    };
    pub const UPTR: Self = Self {
        signed: false,
        kind: IntKind::Special(SpecialInt::Ptr),
    };
    pub const I8: Self = Self {
        signed: true,
        kind: IntKind::Regular(RegularInt::Byte),
    };
    pub const I16: Self = Self {
        signed: true,
        kind: IntKind::Regular(RegularInt::Short),
    };
    pub const I32: Self = Self {
        signed: true,
        kind: IntKind::Regular(RegularInt::Word),
    };
    pub const I64: Self = Self {
        signed: true,
        kind: IntKind::Regular(RegularInt::Long),
    };
    pub const ISIZE: Self = Self {
        signed: true,
        kind: IntKind::Special(SpecialInt::Size),
    };
    pub const IPTR: Self = Self {
        signed: true,
        kind: IntKind::Special(SpecialInt::Ptr),
    };
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum IntKind {
    Regular(RegularInt),
    Special(SpecialInt),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum RegularInt {
    Byte,
    Short,
    Word,
    Long,
}
impl RegularInt {
    pub fn rank(self) -> u8 {
        match self {
            RegularInt::Byte => 0,
            RegularInt::Short => 1,
            RegularInt::Word => 2,
            RegularInt::Long => 3,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SpecialInt {
    Size,
    Ptr,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ArrayTy {
    pub size: u64,
    pub element: Box<Ty>,
}
impl ArrayTy {
    pub fn new(size: u64, element: Ty) -> Self {
        Self {
            size,
            element: Box::new(element),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SliceTy {
    pub element: Box<Ty>,
}
impl SliceTy {
    pub fn new(element: Ty) -> Self {
        Self {
            element: Box::new(element),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PtrTy {
    pub pointee: Box<Ty>,
    pub mutable: bool,
}
impl PtrTy {
    pub fn new(mutable: bool, pointee: Ty) -> Self {
        Self {
            mutable,
            pointee: Box::new(pointee),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FunTy {
    pub ret: Box<Ty>,
    pub params: Vec<Ty>,
}
impl FunTy {
    pub fn new(ret: Ty, params: Vec<Ty>) -> Self {
        Self {
            ret: Box::new(ret),
            params,
        }
    }
}
