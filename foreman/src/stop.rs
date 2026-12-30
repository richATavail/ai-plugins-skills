//! Taking a job back: a session stops one of its own work, and is told of a
//! full run in line whose code has changed since.

use std::path::Path;

use rusqlite::{Connection, params};

use crate::{
	git,
	job::{self, EndedBy, Job, JobKind},
	piece::{self, Subject},
	text::{Moment, line},
	trouble::{Result, refused},
};

/// The branch of what a job is for, and the session that coordinates it;
/// `None` where it is not known any more.
pub(crate) fn owner(read: &Connection, job: &Job) -> Option<(String, String)> {
	match job.subject.as_ref()? {
		Subject::Piece(id) => piece::find(read, &job.project, *id)
			.ok()
			.map(|it| (it.branch, it.session)),
		Subject::Wave(name) => piece::find_wave(read, &job.project, name)
			.ok()
			.map(|it| (it.branch, it.session)),
	}
}

/// Has a job stopped for the session whose work it is for, or that ordered it
/// for none, and says what comes of it. The person can stop any in the view.
///
/// # Errors
/// That there is none such, that it is over, or that it is not the session's.
pub fn ask(
	write: &Connection,
	id: i64,
	session: Option<&str>,
	now: Moment,
) -> Result<String> {
	let job = job::find(write, id)?;
	let Some(session) = session else {
		return refused(
			"only a Claude session stops a job this way. In the view, x stops \
			 the selected one",
		);
	};
	// What is for no work of anybody's, as a try, is of whoever ordered it.
	let by: Option<String> = write.query_row(
		"SELECT session FROM jobs WHERE id = ?1",
		[id],
		|row| row.get(0),
	)?;
	let own = owner(write, &job).map(|(_, own)| own).or(by);
	if own.is_none_or(|own| own != session) {
		// What it is stays with that session.
		return refused(format!(
			"job {id} is of another session's work. The person can stop it in \
			 the view"
		));
	}
	let title = format!("job {id}, {}", line(&job.title()));
	if job.ended_at.is_some() {
		return refused(format!("{title}, is over already: {}", job.how()));
	}
	// Who asked is kept where the end is written, which the runner takes over.
	write.execute(
		"UPDATE jobs SET stop_asked_at = ?2, ended_by = ?3
		 WHERE id = ?1 AND ended_at IS NULL AND stop_asked_at IS NULL",
		params![id, now.0, EndedBy::Session.name()],
	)?;
	if job.began_at.is_some() {
		return Ok(format!("{title}, is being stopped"));
	}
	// Nobody may be waiting at a place that is kept.
	write.execute(
		"UPDATE jobs SET ended_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
		params![id, now.0],
	)?;
	Ok(format!("{title}, is taken out of the line; it never began"))
}

/// The full checks of a session's work that wait in line in a folder whose
/// commit is behind the branch they are for, each by its number with what to
/// say of it: they would run for long on code that is not wanted any more.
///
/// # Errors
/// That the jobs could not be read.
pub fn outdated(
	read: &Connection,
	(project, session): (&str, &str),
) -> Result<Vec<(i64, String)>> {
	let root = Path::new(project);
	let mut all = Vec::new();
	for job in job::open(read)? {
		let is_it = job.project == project
			&& job.kind == JobKind::Full
			&& job.began_at.is_none()
			&& job.host.is_empty();
		if !is_it {
			continue;
		}
		let Some((branch, _)) =
			owner(read, &job).filter(|(_, own)| own == session)
		else {
			continue;
		};
		let Some((head, tip)) = git::commit(Path::new(&job.folder), "HEAD")
			.zip(git::tip(root, &branch))
		else {
			continue;
		};
		if head != tip && git::is_in(root, &head, &tip) {
			all.push((
				job.id,
				format!(
					"Job {id}, {}, still waits, and {} has newer commits than \
					 its folder, {}. It would test {}. If that is not wanted \
					 any more, take it back: foreman stop {id}",
					line(&job.title()),
					line(&branch),
					line(&job.folder),
					head.get(..8).unwrap_or(&head),
					id = job.id
				),
			));
		}
	}
	Ok(all)
}
