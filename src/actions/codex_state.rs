use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;

const GLOBAL_STATE_FILE_NAME: &str = ".codex-global-state.json";
const VISIBLE_TASKS_QUERY: &str = "\
    SELECT id, is_pinned \
    FROM threads \
    WHERE archived = 0 AND preview <> '' \
    ORDER BY recency_at_ms DESC, id DESC";
const REQUIRED_THREAD_COLUMNS: [&str; 5] =
    ["id", "is_pinned", "archived", "preview", "recency_at_ms"];

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct TaskId(String);

impl TaskId {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for TaskId {
    type Error = io::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_task_id(&value)?;
        Ok(Self(value))
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(super) struct ProjectId(String);

impl ProjectId {
    pub(super) fn new(value: String) -> io::Result<Self> {
        if value.is_empty() {
            Err(invalid_data("Codex returned an empty project ID"))
        } else {
            Ok(Self(value))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TaskRecord {
    pub(super) id: TaskId,
    pub(super) is_pinned: bool,
}

#[derive(Clone, Debug)]
pub(super) struct CodexGlobalState {
    pub(super) pinned_task_ids: Vec<TaskId>,
    pub(super) selected_project_id: Option<ProjectId>,
    pub(super) ordered_project_ids: Vec<ProjectId>,
    pub(super) task_project_ids: HashMap<TaskId, ProjectId>,
}

pub(super) struct CodexStateStore {
    codex_home: PathBuf,
    database_path: PathBuf,
    connection: Connection,
    global_state_path: PathBuf,
}

impl CodexStateStore {
    pub(super) fn discover() -> io::Result<Self> {
        let codex_home = codex_home()?;
        Self::discover_in(codex_home)
    }

    fn discover_in(codex_home: PathBuf) -> io::Result<Self> {
        let database_path = find_latest_state_database(&codex_home)?;
        let connection = open_state_database(&database_path)?;
        validate_thread_schema(&connection)?;

        Ok(Self {
            database_path,
            connection,
            global_state_path: codex_home.join(GLOBAL_STATE_FILE_NAME),
            codex_home,
        })
    }

    pub(super) fn visible_tasks_by_recency(&mut self) -> io::Result<Vec<TaskRecord>> {
        match self.query_visible_tasks_by_recency() {
            Ok(tasks) => Ok(tasks),
            Err(initial_error) => {
                self.rediscover_database().map_err(|rediscovery_error| {
                    io::Error::other(format!(
                        "Codex state query failed: {initial_error}; database rediscovery failed: {rediscovery_error}"
                    ))
                })?;
                self.query_visible_tasks_by_recency().map_err(|retry_error| {
                    io::Error::other(format!(
                        "Codex state query failed: {initial_error}; retry against {} failed: {retry_error}",
                        self.database_path.display()
                    ))
                })
            }
        }
    }

    fn query_visible_tasks_by_recency(&self) -> io::Result<Vec<TaskRecord>> {
        let mut statement = self
            .connection
            .prepare(VISIBLE_TASKS_QUERY)
            .map_err(sqlite_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
            })
            .map_err(sqlite_error)?;
        let raw_tasks: Vec<(String, bool)> =
            rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_error)?;

        raw_tasks
            .into_iter()
            .map(|(id, is_pinned)| {
                Ok(TaskRecord {
                    id: id.try_into()?,
                    is_pinned,
                })
            })
            .collect()
    }

    fn rediscover_database(&mut self) -> io::Result<()> {
        let database_path = find_latest_state_database(&self.codex_home)?;
        let connection = open_state_database(&database_path)?;
        validate_thread_schema(&connection)?;
        self.database_path = database_path;
        self.connection = connection;
        Ok(())
    }

    pub(super) fn global_state(&self) -> io::Result<CodexGlobalState> {
        let contents = fs::read_to_string(&self.global_state_path)?;
        parse_global_state(&contents)
    }
}

fn open_state_database(database_path: &Path) -> io::Result<Connection> {
    Connection::open_with_flags(
        database_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(sqlite_error)
}

#[derive(Deserialize)]
struct RawGlobalState {
    #[serde(default, rename = "pinned-thread-ids")]
    pinned_task_ids: Vec<String>,
    #[serde(default, rename = "local-projects")]
    local_projects: HashMap<String, RawLocalProject>,
    #[serde(default, rename = "project-order")]
    project_order: Vec<String>,
    #[serde(default, rename = "selected-project")]
    selected_project: Option<RawProjectReference>,
    #[serde(default, rename = "thread-project-assignments")]
    task_project_assignments: HashMap<String, RawProjectReference>,
}

#[derive(Deserialize)]
struct RawLocalProject {
    #[serde(rename = "createdAt")]
    created_at: u64,
}

#[derive(Deserialize)]
struct RawProjectReference {
    #[serde(rename = "projectId")]
    project_id: String,
}

fn parse_global_state(contents: &str) -> io::Result<CodexGlobalState> {
    let raw_state: RawGlobalState =
        serde_json::from_str(contents).map_err(|error| invalid_data(error.to_string()))?;

    let mut project_creation_times: Vec<(ProjectId, u64)> = raw_state
        .local_projects
        .into_iter()
        .map(|(project_id, project)| Ok((ProjectId::new(project_id)?, project.created_at)))
        .collect::<io::Result<_>>()?;
    project_creation_times
        .sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.0.cmp(&right.0.0)));

    let known_project_ids: HashSet<ProjectId> = project_creation_times
        .iter()
        .map(|(project_id, _)| project_id.clone())
        .collect();
    let ordered_project_ids = order_projects(
        raw_state.project_order,
        project_creation_times,
        &known_project_ids,
    )?;
    let selected_project_id = raw_state
        .selected_project
        .map(|selection| ProjectId::new(selection.project_id))
        .transpose()?;
    if selected_project_id
        .as_ref()
        .is_some_and(|project_id| !known_project_ids.contains(project_id))
    {
        return Err(invalid_data(
            "Codex selected project is absent from local-projects",
        ));
    }

    let pinned_task_ids = raw_state
        .pinned_task_ids
        .into_iter()
        .map(TaskId::try_from)
        .collect::<io::Result<_>>()?;
    let task_project_ids = raw_state
        .task_project_assignments
        .into_iter()
        .map(|(task_id, assignment)| {
            Ok((
                TaskId::try_from(task_id)?,
                ProjectId::new(assignment.project_id)?,
            ))
        })
        .collect::<io::Result<HashMap<_, _>>>()?
        .into_iter()
        .filter(|(_, project_id)| known_project_ids.contains(project_id))
        .collect();

    Ok(CodexGlobalState {
        pinned_task_ids,
        selected_project_id,
        ordered_project_ids,
        task_project_ids,
    })
}

fn order_projects(
    configured_order: Vec<String>,
    project_creation_times: Vec<(ProjectId, u64)>,
    known_project_ids: &HashSet<ProjectId>,
) -> io::Result<Vec<ProjectId>> {
    let mut seen_project_ids: HashSet<ProjectId> = HashSet::new();
    let mut ordered_project_ids: Vec<ProjectId> = Vec::new();

    for configured_project_id in configured_order {
        let project_id = ProjectId::new(configured_project_id)?;
        if known_project_ids.contains(&project_id) && seen_project_ids.insert(project_id.clone()) {
            ordered_project_ids.push(project_id);
        }
    }
    for (project_id, _) in project_creation_times {
        if seen_project_ids.insert(project_id.clone()) {
            ordered_project_ids.push(project_id);
        }
    }

    Ok(ordered_project_ids)
}

fn find_latest_state_database(codex_home: &Path) -> io::Result<PathBuf> {
    let mut latest_database: Option<(u32, PathBuf)> = None;

    for entry in fs::read_dir(codex_home)? {
        let entry = entry?;
        let Some(version) = state_database_version(&entry.file_name()) else {
            continue;
        };
        if !entry.path().is_file() {
            continue;
        }

        if latest_database
            .as_ref()
            .is_none_or(|(latest_version, _)| version > *latest_version)
        {
            latest_database = Some((version, entry.path()));
        }
    }

    latest_database
        .map(|(_, path)| path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no Codex state database was found"))
}

fn state_database_version(file_name: &OsStr) -> Option<u32> {
    file_name
        .to_str()?
        .strip_prefix("state_")?
        .strip_suffix(".sqlite")?
        .parse()
        .ok()
}

fn validate_thread_schema(connection: &Connection) -> io::Result<()> {
    let mut statement = connection
        .prepare("PRAGMA table_info(threads)")
        .map_err(sqlite_error)?;
    let columns: HashSet<String> = statement
        .query_map([], |row| row.get(1))
        .map_err(sqlite_error)?
        .collect::<Result<_, _>>()
        .map_err(sqlite_error)?;
    let mut missing_columns: Vec<&str> = REQUIRED_THREAD_COLUMNS
        .into_iter()
        .filter(|column| !columns.contains(*column))
        .collect();
    missing_columns.sort_unstable();

    if missing_columns.is_empty() {
        Ok(())
    } else {
        Err(invalid_data(format!(
            "Codex thread schema is incompatible; missing columns: {}",
            missing_columns.join(", ")
        )))
    }
}

fn validate_task_id(task_id: &str) -> io::Result<()> {
    let is_valid = !task_id.is_empty()
        && task_id
            .bytes()
            .all(|character| character.is_ascii_hexdigit() || character == b'-');
    if is_valid {
        Ok(())
    } else {
        Err(invalid_data(format!(
            "Codex returned an invalid task ID: {task_id:?}"
        )))
    }
}

fn codex_home() -> io::Result<PathBuf> {
    if let Some(configured_home) = env::var_os("CODEX_HOME") {
        return Ok(PathBuf::from(configured_home));
    }

    env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home_directory| home_directory.join(".codex"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
}

fn sqlite_error(error: rusqlite::Error) -> io::Error {
    io::Error::other(error)
}

fn invalid_data(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use rusqlite::Connection;
    use tempfile::tempdir;

    use super::{
        CodexStateStore, parse_global_state, state_database_version, validate_thread_schema,
    };

    fn create_state_database(path: &Path, task_id: &str) {
        let connection = Connection::open(path).expect("state database");
        connection
            .execute_batch(&format!(
                "CREATE TABLE threads (
                    id TEXT,
                    is_pinned INTEGER,
                    archived INTEGER,
                    preview TEXT,
                    recency_at_ms INTEGER
                );
                INSERT INTO threads VALUES ('{task_id}', 0, 0, 'preview', 1);"
            ))
            .expect("thread fixture");
    }

    #[test]
    #[ignore = "requires local Codex state"]
    fn validates_the_installed_codex_state_contract() {
        let mut store = CodexStateStore::discover().expect("compatible Codex state store");

        store
            .visible_tasks_by_recency()
            .expect("compatible thread records");
        store.global_state().expect("compatible typed global state");
    }

    #[test]
    fn parses_typed_global_state() {
        let state = parse_global_state(
            r#"{
                "pinned-thread-ids": ["019fbf0c-fcff-7b52-bdc7-df1a95501bcf"],
                "local-projects": {
                    "project-old": {"createdAt": 10},
                    "project-new": {"createdAt": 20},
                    "project-priority": {"createdAt": 5}
                },
                "project-order": ["project-priority"],
                "selected-project": {"projectId": "project-new"},
                "thread-project-assignments": {
                    "019fbf0c-fcff-7b52-bdc7-df1a95501bcf": {
                        "projectId": "project-old"
                    }
                }
            }"#,
        )
        .expect("valid global state");

        assert_eq!(state.pinned_task_ids.len(), 1);
        assert_eq!(
            state
                .selected_project_id
                .as_ref()
                .map(|project_id| project_id.0.as_str()),
            Some("project-new")
        );
        assert_eq!(
            state
                .ordered_project_ids
                .iter()
                .map(|project_id| project_id.0.as_str())
                .collect::<Vec<_>>(),
            vec!["project-priority", "project-new", "project-old"]
        );
        assert_eq!(state.task_project_ids.len(), 1);
    }

    #[test]
    fn allows_absent_optional_collections() {
        let state = parse_global_state(r#"{"other-setting": true}"#)
            .expect("optional collections can be absent");

        assert!(state.pinned_task_ids.is_empty());
        assert!(state.ordered_project_ids.is_empty());
        assert!(state.task_project_ids.is_empty());
    }

    #[test]
    fn rejects_wrongly_typed_contract_fields() {
        assert!(parse_global_state(r#"{"pinned-thread-ids": "not-an-array"}"#).is_err());
        assert!(
            parse_global_state(r#"{"local-projects": {"project": {"createdAt": "not-a-number"}}}"#)
                .is_err()
        );
    }

    #[test]
    fn rejects_invalid_task_ids() {
        assert!(parse_global_state(r#"{"pinned-thread-ids": ["../../settings"]}"#).is_err());
    }

    #[test]
    fn extracts_only_versioned_state_database_names() {
        assert_eq!(
            state_database_version(OsStr::new("state_5.sqlite")),
            Some(5)
        );
        assert_eq!(
            state_database_version(OsStr::new("state_12.sqlite")),
            Some(12)
        );
        assert_eq!(state_database_version(OsStr::new("state.sqlite")), None);
        assert_eq!(
            state_database_version(OsStr::new("state_5.sqlite-wal")),
            None
        );
    }

    #[test]
    fn validates_the_required_thread_schema() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        connection
            .execute_batch(
                "CREATE TABLE threads (
                    id TEXT,
                    is_pinned INTEGER,
                    archived INTEGER,
                    preview TEXT,
                    recency_at_ms INTEGER
                );",
            )
            .expect("thread table");

        assert!(validate_thread_schema(&connection).is_ok());
    }

    #[test]
    fn rejects_an_incompatible_thread_schema() {
        let connection = Connection::open_in_memory().expect("in-memory database");
        connection
            .execute_batch("CREATE TABLE threads (id TEXT);")
            .expect("thread table");

        let error = validate_thread_schema(&connection).expect_err("schema must be rejected");
        assert!(error.to_string().contains("archived"));
        assert!(error.to_string().contains("recency_at_ms"));
    }

    #[test]
    fn rediscovers_the_latest_database_after_a_query_failure() {
        let codex_home = tempdir().expect("temporary Codex home");
        create_state_database(
            &codex_home.path().join("state_5.sqlite"),
            "00000000-0000-0000-0000-000000000005",
        );
        let mut store =
            CodexStateStore::discover_in(codex_home.path().to_owned()).expect("state store");

        create_state_database(
            &codex_home.path().join("state_6.sqlite"),
            "00000000-0000-0000-0000-000000000006",
        );
        store.connection = Connection::open_in_memory().expect("failed connection fixture");

        let tasks = store
            .visible_tasks_by_recency()
            .expect("query after database rediscovery");

        assert_eq!(tasks[0].id.as_str(), "00000000-0000-0000-0000-000000000006");
        assert!(store.database_path.ends_with("state_6.sqlite"));
    }
}
