// Adapted RustShare checks for the Node test runner.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { validateDocumentPath, validateSourcePath, validateAttachmentPath, validateAttachmentFilename, isHiddenMetadataFile, sanitizeAttachmentFilename, deduplicateFilename, classifyAttachmentKind } from './validation.ts';

// ---------------------------------------------------------------------------
// validateDocumentPath
// ---------------------------------------------------------------------------

describe('validateDocumentPath', () => {
	it('accepts valid relative paths', () => {
		assert.deepEqual(validateDocumentPath('Notes/my-note'), { valid: true });
		assert.deepEqual(validateDocumentPath('Meetings/2026-05-01/standup'), { valid: true });
		assert.deepEqual(validateDocumentPath('document.md'), { valid: true });
	});

	it('rejects empty or non-string paths', () => {
		assert.equal((validateDocumentPath('')).valid, false);
		assert.equal((validateDocumentPath(null)).valid, false);
		assert.equal((validateDocumentPath(undefined)).valid, false);
	});

	it('rejects absolute paths', () => {
		assert.equal((validateDocumentPath('/etc/passwd')).valid, false);
		assert.equal((validateDocumentPath('C:\\Windows\\system32')).valid, false);
	});

	it('rejects path traversal', () => {
		assert.equal((validateDocumentPath('../secret')).valid, false);
		assert.equal((validateDocumentPath('notes/../../../etc/passwd')).valid, false);
		assert.equal((validateDocumentPath('notes/..\\secret')).valid, false);
		assert.equal((validateDocumentPath('..')).valid, false);
	});
});

// ---------------------------------------------------------------------------
// validateSourcePath
// ---------------------------------------------------------------------------

describe('validateSourcePath', () => {
	it('accepts valid .md paths', () => {
		assert.deepEqual(validateSourcePath('index.md'), { valid: true });
		assert.deepEqual(validateSourcePath('Notes/my-note/index.md'), { valid: true });
		assert.deepEqual(validateSourcePath('document.md'), { valid: true });
	});

	it('rejects non-.md paths', () => {
		assert.equal((validateSourcePath('index.txt')).valid, false);
		assert.equal((validateSourcePath('notes.json')).valid, false);
		assert.equal((validateSourcePath('readme')).valid, false);
	});

	it('rejects absolute paths', () => {
		assert.equal((validateSourcePath('/var/data/index.md')).valid, false);
	});

	it('rejects path traversal', () => {
		assert.equal((validateSourcePath('../index.md')).valid, false);
		assert.equal((validateSourcePath('notes/../../secret.md')).valid, false);
	});

	it('rejects empty values', () => {
		assert.equal((validateSourcePath('')).valid, false);
	});
});

// ---------------------------------------------------------------------------
// validateAttachmentPath
// ---------------------------------------------------------------------------

describe('validateAttachmentPath', () => {
	it('accepts valid attachment paths', () => {
		assert.deepEqual(validateAttachmentPath('./attachments/diagram.png'), { valid: true });
		assert.deepEqual(validateAttachmentPath('attachments/photo.jpg'), { valid: true });
		assert.deepEqual(validateAttachmentPath('./attachments/sub/file.pdf'), { valid: true });
	});

	it('rejects paths outside attachments/', () => {
		assert.equal((validateAttachmentPath('./images/photo.png')).valid, false);
		assert.equal((validateAttachmentPath('document.md')).valid, false);
		assert.equal((validateAttachmentPath('other/attachments/file.png')).valid, false);
	});

	it('rejects absolute paths', () => {
		assert.equal((validateAttachmentPath('/attachments/file.png')).valid, false);
	});

	it('rejects path traversal', () => {
        assert.equal(validateAttachmentPath('./attachments/../../../etc/passwd').valid, false);
		assert.equal((validateAttachmentPath('attachments/../../secret.txt')).valid, false);
	});

	it('rejects hidden metadata files as attachments', () => {
		assert.equal((validateAttachmentPath('./attachments/.rustshare.json')).valid, false);
        assert.equal(validateAttachmentPath('./attachments/index.editor.json').valid, false);
	});

	it('rejects directory-only paths', () => {
		assert.equal((validateAttachmentPath('./attachments/')).valid, false);
	});

	it('rejects empty values', () => {
		assert.equal((validateAttachmentPath('')).valid, false);
	});
});

// ---------------------------------------------------------------------------
// validateAttachmentFilename
// ---------------------------------------------------------------------------

describe('validateAttachmentFilename', () => {
	it('accepts valid filenames', () => {
		assert.deepEqual(validateAttachmentFilename('diagram.png'), { valid: true });
		assert.deepEqual(validateAttachmentFilename('my file (2).pdf'), { valid: true });
		assert.deepEqual(validateAttachmentFilename('report-2026.xlsx'), { valid: true });
		assert.deepEqual(validateAttachmentFilename('photo'), { valid: true });
	});

	it('rejects empty filenames', () => {
		assert.equal((validateAttachmentFilename('')).valid, false);
	});

	it('rejects filenames with path separators', () => {
		assert.equal((validateAttachmentFilename('path/to/file.png')).valid, false);
		assert.equal((validateAttachmentFilename('path\\to\\file.png')).valid, false);
	});

	it('rejects filenames with path traversal', () => {
		assert.equal((validateAttachmentFilename('..secret')).valid, false);
		assert.equal((validateAttachmentFilename('file..txt')).valid, false);
	});

	it('rejects filenames starting with dot', () => {
		assert.equal((validateAttachmentFilename('.hidden')).valid, false);
		assert.equal((validateAttachmentFilename('.gitignore')).valid, false);
	});

	it('rejects hidden metadata filenames', () => {
		assert.equal((validateAttachmentFilename('.rustshare.json')).valid, false);
		assert.equal((validateAttachmentFilename('index.editor.json')).valid, false);
	});

	it('rejects filenames with forbidden characters', () => {
		assert.equal((validateAttachmentFilename('file<name>.txt')).valid, false);
		assert.equal((validateAttachmentFilename('file|name.txt')).valid, false);
		assert.equal((validateAttachmentFilename('file"name".txt')).valid, false);
	});

	it('rejects filenames with leading/trailing whitespace', () => {
		assert.equal((validateAttachmentFilename(' file.txt')).valid, false);
		assert.equal((validateAttachmentFilename('file.txt ')).valid, false);
	});

	it('rejects filenames exceeding max length', () => {
		const longName = 'a'.repeat(256);
		assert.equal((validateAttachmentFilename(longName)).valid, false);
	});
});

// ---------------------------------------------------------------------------
// isHiddenMetadataFile
// ---------------------------------------------------------------------------

describe('isHiddenMetadataFile', () => {
	it('detects .rustshare.json', () => {
		assert.deepEqual(isHiddenMetadataFile('.rustshare.json'), true);
	});

	it('detects .rustshare-prefixed files', () => {
		assert.deepEqual(isHiddenMetadataFile('.rustshare-config'), true);
		assert.deepEqual(isHiddenMetadataFile('.rustshare.backup'), true);
	});

	it('detects *.rustshare.json sidecars', () => {
		assert.deepEqual(isHiddenMetadataFile('My Note.rustshare.json'), true);
		assert.deepEqual(isHiddenMetadataFile('document.rustshare.json'), true);
	});

	it('detects editor cache files', () => {
		assert.deepEqual(isHiddenMetadataFile('index.editor.json'), true);
		assert.deepEqual(isHiddenMetadataFile('document.editor.json'), true);
	});

	it('does not flag normal files', () => {
		assert.deepEqual(isHiddenMetadataFile('diagram.png'), false);
		assert.deepEqual(isHiddenMetadataFile('report.pdf'), false);
		assert.deepEqual(isHiddenMetadataFile('index.md'), false);
		assert.deepEqual(isHiddenMetadataFile('notes.json'), false);
	});

	it('handles edge cases', () => {
		assert.deepEqual(isHiddenMetadataFile(''), false);
		assert.deepEqual(isHiddenMetadataFile(null), false);
	});
});

// ---------------------------------------------------------------------------
// sanitizeAttachmentFilename
// ---------------------------------------------------------------------------

describe('sanitizeAttachmentFilename', () => {
	it('preserves valid filenames', () => {
		assert.deepEqual(sanitizeAttachmentFilename('diagram.png'), 'diagram.png');
		assert.deepEqual(sanitizeAttachmentFilename('my report.pdf'), 'my report.pdf');
	});

	it('strips directory components', () => {
		assert.deepEqual(sanitizeAttachmentFilename('path/to/file.png'), 'file.png');
		assert.deepEqual(sanitizeAttachmentFilename('C:\\Users\\file.txt'), 'file.txt');
	});

	it('replaces forbidden characters', () => {
		assert.deepEqual(sanitizeAttachmentFilename('file<name>.txt'), 'file_name_.txt');
		assert.deepEqual(sanitizeAttachmentFilename('file"name"'), 'file_name_');
	});

	it('removes leading dots', () => {
		assert.deepEqual(sanitizeAttachmentFilename('.hidden'), 'hidden');
		assert.deepEqual(sanitizeAttachmentFilename('..secret'), 'secret');
	});

	it('handles empty and whitespace', () => {
		assert.deepEqual(sanitizeAttachmentFilename(''), 'unnamed');
		assert.deepEqual(sanitizeAttachmentFilename('   '), 'unnamed');
	});

	it('truncates long filenames preserving extension', () => {
		const longBase = 'a'.repeat(300);
		const result = sanitizeAttachmentFilename(`${longBase}.pdf`);
		assert.ok(result.length <= 255);
		assert.deepEqual(result.endsWith('.pdf'), true);
	});
});

// ---------------------------------------------------------------------------
// deduplicateFilename
// ---------------------------------------------------------------------------

describe('deduplicateFilename', () => {
	it('returns original if no collision', () => {
		assert.deepEqual(deduplicateFilename('photo.png', new Set()), 'photo.png');
		assert.deepEqual(deduplicateFilename('photo.png', new Set(['other.png'])), 'photo.png');
	});

	it('appends numeric suffix on collision', () => {
		assert.deepEqual(deduplicateFilename('photo.png', new Set(['photo.png'])), 'photo (2).png');
	});

	it('increments suffix for multiple collisions', () => {
		const existing = new Set(['photo.png', 'photo (2).png', 'photo (3).png']);
		assert.deepEqual(deduplicateFilename('photo.png', existing), 'photo (4).png');
	});

	it('handles files without extension', () => {
		assert.deepEqual(deduplicateFilename('README', new Set(['README'])), 'README (2)');
	});
});

// ---------------------------------------------------------------------------
// classifyAttachmentKind
// ---------------------------------------------------------------------------

describe('classifyAttachmentKind', () => {
	it('classifies images', () => {
		assert.deepEqual(classifyAttachmentKind('image/png'), 'image');
		assert.deepEqual(classifyAttachmentKind('image/jpeg'), 'image');
		assert.deepEqual(classifyAttachmentKind('image/svg+xml'), 'image');
	});

	it('classifies PDFs', () => {
		assert.deepEqual(classifyAttachmentKind('application/pdf'), 'pdf');
		assert.deepEqual(classifyAttachmentKind('application/octet-stream', 'report.pdf'), 'pdf');
	});

	it('classifies documents', () => {
		assert.deepEqual(classifyAttachmentKind('application/msword'), 'document');
		assert.deepEqual(
			classifyAttachmentKind(
				'application/vnd.openxmlformats-officedocument.wordprocessingml.document'
			)
		, 'document');
	});

	it('classifies spreadsheets', () => {
		assert.deepEqual(classifyAttachmentKind('application/vnd.ms-excel'), 'spreadsheet');
		assert.deepEqual(classifyAttachmentKind('application/octet-stream', 'data.xlsx'), 'spreadsheet');
	});

	it('classifies archives', () => {
		assert.deepEqual(classifyAttachmentKind('application/zip'), 'archive');
		assert.deepEqual(classifyAttachmentKind('application/gzip'), 'archive');
		assert.deepEqual(classifyAttachmentKind('application/octet-stream', 'backup.tar.gz'), 'archive');
	});

	it('defaults to other for unknown types', () => {
		assert.deepEqual(classifyAttachmentKind('application/octet-stream'), 'other');
		assert.deepEqual(classifyAttachmentKind('video/mp4'), 'other');
	});
});
