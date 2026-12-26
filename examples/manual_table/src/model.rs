use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowId(pub u64);

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    Id,
    Title,
    Value,
    Status,
}

impl Column {
    pub const ALL: [Self; 4] = [Self::Id, Self::Title, Self::Value, Self::Status];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Id => "ID",
            Self::Title => "Title",
            Self::Value => "Value",
            Self::Status => "Status",
        }
    }

    pub const fn editable(self) -> bool {
        !matches!(self, Self::Id)
    }

    pub const fn index(self) -> usize {
        match self {
            Self::Id => 0,
            Self::Title => 1,
            Self::Value => 2,
            Self::Status => 3,
        }
    }
}

#[derive(Clone, Debug)]
struct Row {
    id: RowId,
    id_text: Arc<str>,
    title: Arc<str>,
    title_key: Arc<str>,
    value: Arc<str>,
    value_key: Arc<str>,
    value_number: Option<i64>,
    status: Arc<str>,
    status_key: Arc<str>,
}

impl Row {
    fn new(
        id: RowId,
        title: impl Into<String>,
        value: impl Into<String>,
        status: impl Into<String>,
    ) -> Self {
        let title: Arc<str> = Arc::from(title.into());
        let value: Arc<str> = Arc::from(value.into());
        let status: Arc<str> = Arc::from(status.into());
        Self {
            id,
            id_text: Arc::from(id.0.to_string()),
            title_key: Arc::from(title.to_lowercase()),
            title,
            value_number: value.parse::<i64>().ok(),
            value_key: Arc::from(value.to_lowercase()),
            value,
            status_key: Arc::from(status.to_lowercase()),
            status,
        }
    }

    fn cell(&self, column: Column) -> Arc<str> {
        match column {
            Column::Id => Arc::clone(&self.id_text),
            Column::Title => Arc::clone(&self.title),
            Column::Value => Arc::clone(&self.value),
            Column::Status => Arc::clone(&self.status),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TableModel {
    rows: Vec<Row>,
    index: HashMap<RowId, usize>,
    order: Vec<RowId>,
    view_index: HashMap<RowId, usize>,
    sort: Option<(Column, bool)>,
    next_id: u64,
    version: u64,
}

impl TableModel {
    pub fn generate(count: usize) -> Self {
        let mut rows = Vec::with_capacity(count);
        let mut state = 0x5eed_1234_9abc_def0u64;
        for index in 1..=count {
            let id = RowId(index as u64);
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            rows.push(Row::new(
                id,
                format!("Note {index}"),
                ((index * 37) % 10_000).to_string(),
                ["todo", "doing", "done"][((state >> 33) % 3) as usize],
            ));
        }
        let mut model = Self {
            rows,
            index: HashMap::new(),
            order: Vec::new(),
            view_index: HashMap::new(),
            sort: None,
            next_id: count as u64 + 1,
            version: 0,
        };
        model.rebuild();
        model
    }

    fn rebuild(&mut self) {
        self.index.clear();
        for (index, row) in self.rows.iter().enumerate() {
            self.index.insert(row.id, index);
        }
        self.order.clear();
        if let Some((column, descending)) = self.sort {
            let mut indices: Vec<usize> = (0..self.rows.len()).collect();
            indices.sort_by(|&left, &right| {
                let ordering = compare(&self.rows[left], &self.rows[right], column);
                if descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            });
            self.order
                .extend(indices.into_iter().map(|index| self.rows[index].id));
        } else {
            self.order.extend(self.rows.iter().map(|row| row.id));
        }
        self.rebuild_view_index();
    }

    fn rebuild_view_index(&mut self) {
        self.view_index.clear();
        for (position, &id) in self.order.iter().enumerate() {
            self.view_index.insert(id, position);
        }
    }

    fn update_view_index_from(&mut self, start: usize) {
        for (position, &id) in self.order.iter().enumerate().skip(start) {
            self.view_index.insert(id, position);
        }
    }

    fn compare_at(&self, left: RowId, right: &Row, column: Column, descending: bool) -> Ordering {
        let ordering = compare(&self.rows[self.index[&left]], right, column);
        if descending {
            ordering.reverse()
        } else {
            ordering
        }
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    pub fn has_row(&self, id: RowId) -> bool {
        self.index.contains_key(&id)
    }

    pub fn row_at_view(&self, index: usize) -> Option<RowId> {
        self.order.get(index).copied()
    }

    pub fn view_index(&self, id: RowId) -> Option<usize> {
        self.view_index.get(&id).copied()
    }

    pub fn cell(&self, id: RowId, column: Column) -> Option<Arc<str>> {
        self.index
            .get(&id)
            .map(|&index| self.rows[index].cell(column))
    }

    pub fn sort_order(&self) -> Option<(Column, bool)> {
        self.sort
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    fn changed(&mut self) {
        self.version = self.version.wrapping_add(1);
    }

    pub fn sort_by(&mut self, column: Column) {
        self.sort = match self.sort {
            Some((current, descending)) if current == column => Some((column, !descending)),
            _ => Some((column, false)),
        };
        self.rebuild();
        self.changed();
    }

    pub fn add_row(&mut self) -> RowId {
        let id = RowId(self.next_id);
        self.next_id += 1;
        let row = Row::new(id, format!("New row {}", id.0), "0", "todo");
        let index = self.rows.len();
        let position = if let Some((column, descending)) = self.sort {
            self.order.partition_point(|&existing| {
                self.compare_at(existing, &row, column, descending).is_le()
            })
        } else {
            self.order.len()
        };
        self.rows.push(row);
        self.index.insert(id, index);
        self.order.insert(position, id);
        self.view_index.insert(id, position);
        self.update_view_index_from(position + 1);
        self.changed();
        id
    }

    pub fn delete_row(&mut self, id: RowId) -> bool {
        let Some(index) = self.index.get(&id).copied() else {
            return false;
        };
        let last = self.rows.len() - 1;
        self.rows.swap_remove(index);
        self.index.remove(&id);
        if index != last {
            let moved = self.rows[index].id;
            self.index.insert(moved, index);
        }
        if let Some(position) = self.view_index.get(&id).copied() {
            self.order.remove(position);
            self.view_index.remove(&id);
            self.update_view_index_from(position);
        }
        self.changed();
        true
    }

    pub fn set_cell(&mut self, id: RowId, column: Column, text: String) -> bool {
        if !column.editable() {
            return false;
        }
        let Some(&index) = self.index.get(&id) else {
            return false;
        };
        let current = &self.rows[index];
        let same = match column {
            Column::Title => current.title.as_ref() == text,
            Column::Value => current.value.as_ref() == text,
            Column::Status => current.status.as_ref() == text,
            Column::Id => true,
        };
        if same {
            return false;
        }
        let row = &mut self.rows[index];
        match column {
            Column::Title => {
                row.title_key = Arc::from(text.to_lowercase());
                row.title = Arc::from(text);
            }
            Column::Value => {
                row.value_key = Arc::from(text.to_lowercase());
                row.value_number = text.parse::<i64>().ok();
                row.value = Arc::from(text);
            }
            Column::Status => {
                row.status_key = Arc::from(text.to_lowercase());
                row.status = Arc::from(text);
            }
            Column::Id => {}
        }
        if let Some((sorted, descending)) = self.sort
            && sorted == column
            && let Some(position) = self.view_index.get(&id).copied()
        {
            let updated = row.clone();
            self.order.remove(position);
            let new_position = self.order.partition_point(|&existing| {
                let ordering = compare(&self.rows[self.index[&existing]], &updated, column);
                let ordering = if descending {
                    ordering.reverse()
                } else {
                    ordering
                };
                ordering.is_le()
            });
            self.order.insert(new_position, id);
            self.update_view_index_from(new_position);
        }
        self.changed();
        true
    }
}

fn compare(left: &Row, right: &Row, column: Column) -> Ordering {
    match column {
        Column::Id => left.id.cmp(&right.id),
        Column::Value => match (left.value_number, right.value_number) {
            (Some(left), Some(right)) => left.cmp(&right),
            _ => left.value_key.cmp(&right.value_key),
        },
        Column::Title => left.title_key.cmp(&right.title_key),
        Column::Status => left.status_key.cmp(&right.status_key),
    }
}

#[cfg(test)]
mod tests {
    use super::{Column, TableModel};

    #[test]
    fn generated_rows_follow_the_reference_sequence() {
        let model = TableModel::generate(3);
        let first = model.row_at_view(0).unwrap();
        assert_eq!(model.cell(first, Column::Title).unwrap().as_ref(), "Note 1");
        assert_eq!(model.cell(first, Column::Value).unwrap().as_ref(), "37");
    }

    #[test]
    fn sorting_toggles_direction_without_losing_rows() {
        let mut model = TableModel::generate(3);
        model.sort_by(Column::Title);
        assert_eq!(model.row_at_view(0).unwrap().0, 1);
        model.sort_by(Column::Title);
        assert_eq!(model.row_at_view(0).unwrap().0, 3);
        assert_eq!(model.row_count(), 3);
    }
}
