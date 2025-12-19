use std::ops::Index;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Span {
    start: u32,
    length: u32,
}
impl Span {
    pub fn new(start: u32, length: u32) -> Self {
        Self { start, length }
    }

    pub fn start(self) -> u32 {
        self.start
    }
    pub fn length(self) -> u32 {
        self.length
    }
    pub fn end(self) -> u32 {
        self.start + self.length
    }

    pub fn from_points(start: u32, end: u32) -> Self {
        Self::new(start, end - start)
    }
    pub fn merge(a: Self, b: Self) -> Self {
        let start = a.start.min(b.start);
        let end = a.end().max(b.end());
        Self::from_points(start, end)
    }
}
impl Index<Span> for str {
    type Output = str;
    fn index(&self, index: Span) -> &Self::Output {
        let start = index.start() as usize;
        let end = index.end() as usize;
        &self[start..end]
    }
}
