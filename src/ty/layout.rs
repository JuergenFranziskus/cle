#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Size(u64);
impl Size {
    pub fn new(bytes: u64) -> Self {
        Self(bytes)
    }

    pub fn bytes(self) -> u64 {
        self.0
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Align(u8);
impl Align {
    pub fn new(bytes: u64) -> Self {
        assert!(bytes.is_power_of_two());
        let log = bytes.ilog2() as u8;
        Self(log)
    }

    pub fn bytes(self) -> u64 {
        1 << self.0
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TyLayout {
    size: Option<Size>,
    align: Align,
}
impl TyLayout {
    pub fn new(size: u64, align: u64) -> Self {
        let size = Size::new(size);
        let align = Align::new(align);
        assert_eq!(size.bytes() % align.bytes(), 0);

        Self {
            size: Some(size),
            align,
        }
    }
    pub fn no_size(align: u64) -> Self {
        let align = Align::new(align);
        Self { size: None, align }
    }

    pub fn has_size(self) -> bool {
        self.size.is_some()
    }
    pub fn size(self) -> Size {
        self.size.unwrap()
    }
    pub fn size_maybe(self) -> Option<Size> {
        self.size
    }
    pub fn align(self) -> Align {
        self.align
    }

    pub fn bytes(self) -> (u64, u64) {
        (self.size().bytes(), self.align().bytes())
    }
    pub fn bytes_signed(self) -> (i64, i64) {
        (self.size().bytes() as i64, self.align.bytes() as i64)
    }

    pub fn merge(self, other: Self) -> Self {
        assert!(self.has_size());
        assert!(other.has_size());
        let align = self.align.bytes().max(other.align.bytes());
        let mut size = self.size().bytes().max(other.size().bytes());
        while size % align != 0 {
            size += 1;
        }
        Self::new(size, align)
    }
}
