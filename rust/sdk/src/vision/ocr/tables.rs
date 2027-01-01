//! Suggest regular grids for review. Every cell points to an existing OCR line.
use super::Region;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct Table {
    rows: Vec<Vec<usize>>,
}

fn same_row(a: Region, b: Region) -> bool {
    let overlap = (a.y + a.height)
        .min(b.y + b.height)
        .saturating_sub(a.y.max(b.y));
    2 * overlap >= a.height.max(b.height)
}

// Left-aligned labels, centred headings and right-aligned amounts can have
// different widths. Require one consistent alignment per column for the run.
fn aligned(a: Region, b: Region) -> u8 {
    let tolerance = a.height.min(b.height);
    let left = a.x.abs_diff(b.x) * 2 <= tolerance;
    let centre = (2 * a.x + a.width).abs_diff(2 * b.x + b.width) <= tolerance;
    let right = (a.x + a.width).abs_diff(b.x + b.width) * 2 <= tolerance;
    u8::from(left) | (u8::from(centre) << 1) | (u8::from(right) << 2)
}

pub(super) fn detect(boxes: &[Region]) -> Vec<Table> {
    let mut order: Vec<_> = (0..boxes.len()).collect();
    order.sort_by_key(|&i| 2 * boxes[i].y + boxes[i].height);
    let mut rows: Vec<Vec<usize>> = vec![];
    for i in order {
        if let Some(row) = rows
            .last_mut()
            .filter(|row| same_row(boxes[row[0]], boxes[i]))
        {
            row.push(i);
        } else {
            rows.push(vec![i]);
        }
    }
    for row in &mut rows {
        row.sort_by_key(|&i| boxes[i].x);
        if row.windows(2).any(|pair| {
            let (left, right) = (boxes[pair[0]], boxes[pair[1]]);
            left.x + left.width + left.height.min(right.height) / 3 > right.x
        }) {
            row.clear();
        }
    }
    let mut tables = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let first = &rows[start];
        if first.len() < 2 {
            start += 1;
            continue;
        }
        let mut anchors = vec![7; first.len()];
        let mut end = start + 1;
        while end < rows.len() && rows[end].len() == first.len() {
            let previous = boxes[rows[end - 1][0]];
            let next = boxes[rows[end][0]];
            if next.y > previous.y + 3 * previous.height.max(next.height) {
                break;
            }
            for (col, anchor) in anchors.iter_mut().enumerate() {
                *anchor &= aligned(boxes[first[col]], boxes[rows[end][col]]);
            }
            if anchors.contains(&0) {
                break;
            }
            end += 1;
        }
        if end - start >= 3 {
            tables.push(Table {
                rows: rows[start..end].to_vec(),
            });
            start = end;
        } else {
            start += 1;
        }
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cell(x: u32, y: u32, width: u32) -> Region {
        Region {
            x,
            y,
            width,
            height: 20,
        }
    }

    #[test]
    fn layout_keeps_original_indices_and_right_aligned_amounts() {
        let boxes = [
            cell(10, 0, 180),
            cell(155, 43, 35),
            cell(10, 40, 50),
            cell(9, 80, 74),
            cell(130, 79, 60),
            cell(11, 120, 56),
            cell(170, 120, 20),
        ];
        let found = detect(&boxes);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rows, [vec![2, 1], vec![3, 4], vec![5, 6]]);
    }

    #[test]
    fn gaps_missing_columns_overlaps_and_drift_do_not_form_tables() {
        for last in [
            cell(130, 160, 40),
            cell(50, 80, 40),
            cell(205, 80, 40),
            cell(130, 100, 40),
        ] {
            let boxes = [
                cell(10, 0, 80),
                cell(130, 0, 40),
                cell(10, 40, 80),
                cell(130, 40, 40),
                cell(10, 80, 80),
                last,
            ];
            assert!(detect(&boxes).is_empty());
        }
    }
}
