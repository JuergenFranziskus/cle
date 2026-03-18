use std::ops::Index;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    start: usize,
    length: usize,
}
impl Span {
    pub fn new(start: usize, length: usize) -> Self {
        Self { start, length }
    }
    pub fn from_points(start: usize, end: usize) -> Self {
        assert!(start <= end);
        let length = end - start;
        Self::new(start, length)
    }
    pub fn merge(a: Self, b: Self) -> Self {
        let start = a.start().min(b.start());
        let end = a.end().max(b.end());
        Self::from_points(start, end)
    }

    pub fn start(self) -> usize {
        self.start
    }
    pub fn length(self) -> usize {
        self.length
    }
    pub fn end(self) -> usize {
        self.start + self.length
    }
}
impl Index<Span> for str {
    type Output = str;
    fn index(&self, index: Span) -> &Self::Output {
        let range = index.start()..index.end();
        &self[range]
    }
}
impl Index<Span> for String {
    type Output = str;
    fn index(&self, index: Span) -> &Self::Output {
        let range = index.start()..index.end();
        &self[range]
    }
}
