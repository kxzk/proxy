use std::collections::{HashMap, HashSet};

use super::codex_state::{CodexGlobalState, ProjectId, TaskId, TaskRecord};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SequenceDirection {
    Previous,
    Next,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ProjectNavigationTarget {
    pub(super) project_id: ProjectId,
    pub(super) task_id: TaskId,
}

pub(super) fn most_recent_pinned_task(
    tasks_by_recency: &[TaskRecord],
    pinned_task_ids: &[TaskId],
) -> Option<TaskId> {
    let pinned_task_ids: HashSet<&TaskId> = pinned_task_ids.iter().collect();
    tasks_by_recency
        .iter()
        .find(|task| pinned_task_ids.contains(&task.id))
        .map(|task| task.id.clone())
}

pub(super) fn adjacent_pinned_task(
    tasks_by_recency: &[TaskRecord],
    pinned_task_ids: &[TaskId],
    current_task_id: Option<&TaskId>,
    direction: SequenceDirection,
) -> Option<TaskId> {
    let visible_task_ids: HashSet<&TaskId> = tasks_by_recency.iter().map(|task| &task.id).collect();
    let visible_pinned_task_ids: Vec<TaskId> = pinned_task_ids
        .iter()
        .filter(|task_id| visible_task_ids.contains(task_id))
        .cloned()
        .collect();

    adjacent_item(&visible_pinned_task_ids, current_task_id, direction).cloned()
}

pub(super) fn adjacent_project_task(
    tasks_by_recency: &[TaskRecord],
    project_state: &CodexGlobalState,
    current_project_id: Option<&ProjectId>,
    direction: SequenceDirection,
) -> Option<ProjectNavigationTarget> {
    let mut most_recent_task_by_project: HashMap<ProjectId, TaskId> = HashMap::new();
    for task in tasks_by_recency {
        let Some(project_id) = project_state.task_project_ids.get(&task.id) else {
            continue;
        };
        most_recent_task_by_project
            .entry(project_id.clone())
            .or_insert_with(|| task.id.clone());
    }

    let navigable_project_ids: Vec<ProjectId> = project_state
        .ordered_project_ids
        .iter()
        .filter(|project_id| most_recent_task_by_project.contains_key(project_id))
        .cloned()
        .collect();
    let project_id = adjacent_item(&navigable_project_ids, current_project_id, direction)?.clone();
    let task_id = most_recent_task_by_project.get(&project_id)?.clone();

    Some(ProjectNavigationTarget {
        project_id,
        task_id,
    })
}

fn adjacent_item<'a, T: PartialEq>(
    items: &'a [T],
    current_item: Option<&T>,
    direction: SequenceDirection,
) -> Option<&'a T> {
    if items.is_empty() {
        return None;
    }

    let current_index = current_item
        .and_then(|current_item| items.iter().position(|candidate| candidate == current_item));
    let target_index = match (current_index, direction) {
        (Some(0), SequenceDirection::Previous) | (None, SequenceDirection::Previous) => {
            items.len() - 1
        }
        (Some(index), SequenceDirection::Previous) => index - 1,
        (Some(index), SequenceDirection::Next) => (index + 1) % items.len(),
        (None, SequenceDirection::Next) => 0,
    };
    items.get(target_index)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        ProjectNavigationTarget, SequenceDirection, adjacent_item, adjacent_pinned_task,
        adjacent_project_task, most_recent_pinned_task,
    };
    use crate::actions::codex_state::{CodexGlobalState, ProjectId, TaskId, TaskRecord};

    fn task_id(value: &str) -> TaskId {
        value.to_owned().try_into().expect("valid task ID")
    }

    fn project_id(value: &str) -> ProjectId {
        ProjectId::new(value.to_owned()).expect("valid project ID")
    }

    fn task(value: &str, is_pinned: bool) -> TaskRecord {
        TaskRecord {
            id: task_id(value),
            is_pinned,
        }
    }

    #[test]
    fn selects_adjacent_items_and_wraps_at_each_end() {
        let items = vec!["first", "second", "third"];

        assert_eq!(
            adjacent_item(&items, Some(&"first"), SequenceDirection::Previous),
            Some(&"third")
        );
        assert_eq!(
            adjacent_item(&items, Some(&"third"), SequenceDirection::Next),
            Some(&"first")
        );
        assert_eq!(
            adjacent_item(&items, None, SequenceDirection::Previous),
            Some(&"third")
        );
        assert_eq!(
            adjacent_item(&items, None, SequenceDirection::Next),
            Some(&"first")
        );
    }

    #[test]
    fn selects_the_most_recent_visible_pinned_task() {
        let recent_unpinned = task("00000000-0000-0000-0000-000000000001", false);
        let recent_pinned = task("00000000-0000-0000-0000-000000000002", true);
        let older_pinned = task("00000000-0000-0000-0000-000000000003", true);
        let tasks = vec![recent_unpinned, recent_pinned.clone(), older_pinned.clone()];
        let pinned_order = vec![older_pinned.id, recent_pinned.id.clone()];

        assert_eq!(
            most_recent_pinned_task(&tasks, &pinned_order),
            Some(recent_pinned.id)
        );
    }

    #[test]
    fn navigates_only_pinned_tasks_that_are_still_visible() {
        let first = task("00000000-0000-0000-0000-000000000001", true);
        let second = task("00000000-0000-0000-0000-000000000002", true);
        let archived = task_id("00000000-0000-0000-0000-000000000003");
        let tasks = vec![first.clone(), second.clone()];
        let pinned_order = vec![first.id.clone(), archived, second.id.clone()];

        assert_eq!(
            adjacent_pinned_task(
                &tasks,
                &pinned_order,
                Some(&first.id),
                SequenceDirection::Next,
            ),
            Some(second.id)
        );
    }

    #[test]
    fn selects_the_most_recent_task_in_the_adjacent_project() {
        let first_task = task("00000000-0000-0000-0000-000000000001", false);
        let second_recent = task("00000000-0000-0000-0000-000000000002", false);
        let second_old = task("00000000-0000-0000-0000-000000000003", false);
        let first_project = project_id("first-project");
        let second_project = project_id("second-project");
        let task_project_ids = HashMap::from([
            (first_task.id.clone(), first_project.clone()),
            (second_recent.id.clone(), second_project.clone()),
            (second_old.id.clone(), second_project.clone()),
        ]);
        let state = CodexGlobalState {
            pinned_task_ids: Vec::new(),
            selected_project_id: Some(first_project.clone()),
            ordered_project_ids: vec![first_project.clone(), second_project.clone()],
            task_project_ids,
        };

        assert_eq!(
            adjacent_project_task(
                &[first_task, second_recent.clone(), second_old],
                &state,
                Some(&first_project),
                SequenceDirection::Next,
            ),
            Some(ProjectNavigationTarget {
                project_id: second_project,
                task_id: second_recent.id,
            })
        );
    }
}
