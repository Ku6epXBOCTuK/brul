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
    view_pos: usize,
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
            view_pos: 0,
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
    order: Vec<usize>,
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
            sort: None,
            next_id: count as u64 + 1,
            version: 0,
        };
        model.rebuild();
        model
    }

    fn rebuild(&mut self) {
        self.index.clear();
        for (slot, row) in self.rows.iter().enumerate() {
            self.index.insert(row.id, slot);
        }
        self.order = (0..self.rows.len()).collect();
        if let Some((column, descending)) = self.sort {
            self.order.sort_by(|&left, &right| {
                let ordering = compare(&self.rows[left], &self.rows[right], column);
                if descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            });
        }
        self.rebuild_view_positions(0);
    }

    fn rebuild_view_positions(&mut self, from: usize) {
        for position in from..self.order.len() {
            self.rows[self.order[position]].view_pos = position;
        }
    }

    fn compare_at(&self, slot: usize, row: &Row, column: Column, descending: bool) -> Ordering {
        let ordering = compare(&self.rows[slot], row, column);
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
        self.order.get(index).map(|&slot| self.rows[slot].id)
    }

    pub fn view_index(&self, id: RowId) -> Option<usize> {
        self.index.get(&id).map(|&slot| self.rows[slot].view_pos)
    }

    pub fn cell(&self, id: RowId, column: Column) -> Option<Arc<str>> {
        self.index
            .get(&id)
            .map(|&slot| self.rows[slot].cell(column))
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
        let position = if let Some((column, descending)) = self.sort {
            self.order.partition_point(|&existing| {
                self.compare_at(existing, &row, column, descending).is_le()
            })
        } else {
            self.order.len()
        };
        let slot = self.rows.len();
        self.rows.push(row);
        self.index.insert(id, slot);
        self.order.insert(position, slot);
        self.rebuild_view_positions(position);
        self.changed();
        id
    }

    pub fn delete_row(&mut self, id: RowId) -> bool {
        let Some(slot) = self.index.get(&id).copied() else {
            return false;
        };
        let position = self.rows[slot].view_pos;
        let last = self.rows.len() - 1;
        self.rows.swap_remove(slot);
        self.index.remove(&id);
        if slot != last {
            let moved = self.rows[slot].id;
            self.index.insert(moved, slot);
            let moved_position = self.rows[slot].view_pos;
            self.order[moved_position] = slot;
        }
        self.order.remove(position);
        self.rebuild_view_positions(position);
        self.changed();
        true
    }

    pub fn set_cell(&mut self, id: RowId, column: Column, text: String) -> bool {
        if !column.editable() {
            return false;
        }
        let Some(&slot) = self.index.get(&id) else {
            return false;
        };
        let current = &self.rows[slot];
        let same = match column {
            Column::Title => current.title.as_ref() == text,
            Column::Value => current.value.as_ref() == text,
            Column::Status => current.status.as_ref() == text,
            Column::Id => true,
        };
        if same {
            return false;
        }
        let row = &mut self.rows[slot];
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
        {
            let position = self.rows[slot].view_pos;
            let updated = self.rows[slot].clone();
            self.order.remove(position);
            let new_position = self.order.partition_point(|&existing| {
                self.compare_at(existing, &updated, column, descending)
                    .is_le()
            });
            self.order.insert(new_position, slot);
            self.rebuild_view_positions(position.min(new_position));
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

    fn assert_view_positions(model: &TableModel) {
        let mut rows = Vec::new();
        for position in 0..model.row_count() {
            let id = model.row_at_view(position).expect("row");
            assert_eq!(model.view_index(id), Some(position));
            rows.push(id);
        }
        rows.sort();
        rows.dedup();
        assert_eq!(rows.len(), model.row_count());
    }

    #[test]
    fn view_positions_stay_consistent_across_edits() {
        let mut model = TableModel::generate(8);
        assert_view_positions(&model);
        model.sort_by(Column::Value);
        assert_view_positions(&model);
        let added = model.add_row();
        assert_view_positions(&model);
        assert!(model.set_cell(added, Column::Value, "9500".to_owned()));
        assert_view_positions(&model);
        assert!(model.delete_row(model.row_at_view(3).unwrap()));
        assert_view_positions(&model);
    }

    #[test]
    fn set_cell_updates_positions_when_a_row_moves_right() {
        let mut model = TableModel::generate(3);
        model.sort_by(Column::Value);
        assert_eq!(model.view_index(super::RowId(1)), Some(0));
        assert!(model.set_cell(super::RowId(1), Column::Value, "200".to_owned()));
        assert_eq!(model.view_index(super::RowId(1)), Some(2));
        assert_eq!(model.view_index(super::RowId(2)), Some(0));
        assert_eq!(model.view_index(super::RowId(3)), Some(1));
        assert_view_positions(&model);
    }
}
