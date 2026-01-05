use std::{collections::HashMap, hash::Hash, ops::Index};

#[derive(Clone, Debug)]
pub struct Intern<T> {
    array: Vec<T>,
    map: HashMap<T, usize>,
}
impl<T: Hash + Eq + Clone> Intern<T> {
    pub fn new() -> Self {
        Self {
            array: Vec::new(),
            map: HashMap::new(),
        }
    }

    pub fn insert(&mut self, item: T) -> usize {
        if let Some(index) = self.map.get(&item) {
            *index
        } else {
            let index = self.array.len();
            self.array.push(item.clone());
            self.map.insert(item, index);
            index
        }
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.array.get(index)
    }
}
impl<T> Index<usize> for Intern<T> {
    type Output = T;

    fn index(&self, index: usize) -> &Self::Output {
        &self.array[index]
    }
}
