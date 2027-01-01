// Adapted RustShare checks for the Node test runner.
import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { resolveDocumentPaths, detectStorageType } from './paths.ts';

// ---------------------------------------------------------------------------
// detectStorageType
// ---------------------------------------------------------------------------

describe('detectStorageType', () => {
	it('detects folder-backed from "index.md"', () => {
		assert.deepEqual(detectStorageType({ sourcePath: 'index.md' }), 'folder-backed');
	});

	it('detects folder-backed from path ending in /index.md', () => {
		assert.deepEqual(detectStorageType({ sourcePath: 'Notes/my-note/index.md' }), 'folder-backed');
	});

	it('detects folder-backed from .rustshare.json metadataPath', () => {
		assert.deepEqual(detectStorageType({ sourcePath: 'doc.md', metadataPath: '.rustshare.json' }),
			'folder-backed'
		);
	});

	it('detects folder-backed from module context', () => {
		assert.deepEqual(
			detectStorageType({
				sourcePath: 'doc.md',
				applicationId: 'io.elembra.notes',
				rootPath: '/Workspace/Notes'
			})
		, 'folder-backed');
	});

	it('detects single-file for plain .md paths', () => {
		assert.deepEqual(detectStorageType({ sourcePath: 'Documents/readme.md' }), 'single-file');
		assert.deepEqual(detectStorageType({ sourcePath: 'notes.md' }), 'single-file');
	});
});

// ---------------------------------------------------------------------------
// resolveDocumentPaths — folder-backed
// ---------------------------------------------------------------------------

describe('resolveDocumentPaths (folder-backed)', () => {
	it('resolves from explicit index.md path', () => {
		const target = {
			sourcePath: 'Notes/brainstorm/index.md'
		};
		const paths = resolveDocumentPaths(target);

		assert.deepEqual(paths.storageType, 'folder-backed');
		assert.deepEqual(paths.sourcePath, 'Notes/brainstorm/index.md');
		assert.deepEqual(paths.metadataPath, 'Notes/brainstorm/.rustshare.json');
		assert.deepEqual(paths.attachmentsPath, 'Notes/brainstorm/attachments');
		assert.deepEqual(paths.editorCachePath, 'Notes/brainstorm/index.editor.json');
		assert.deepEqual(paths.documentDir, 'Notes/brainstorm');
	});

	it('resolves from bare index.md with rootPath', () => {
		const target = {
			sourcePath: 'index.md',
			rootPath: 'Meetings/standup-2026-05-01'
		};
		const paths = resolveDocumentPaths(target);

		assert.deepEqual(paths.storageType, 'folder-backed');
		assert.deepEqual(paths.sourcePath, 'Meetings/standup-2026-05-01/index.md');
		assert.deepEqual(paths.documentDir, 'Meetings/standup-2026-05-01');
	});

	it('respects explicit metadataPath and attachmentsPath', () => {
		const target = {
			sourcePath: 'Notes/doc/index.md',
			metadataPath: 'Notes/doc/custom-meta.json',
			attachmentsPath: 'Notes/doc/assets'
		};
		const paths = resolveDocumentPaths(target);

		assert.deepEqual(paths.metadataPath, 'Notes/doc/custom-meta.json');
		assert.deepEqual(paths.attachmentsPath, 'Notes/doc/assets');
	});
});

// ---------------------------------------------------------------------------
// resolveDocumentPaths — single-file
// ---------------------------------------------------------------------------

describe('resolveDocumentPaths (single-file)', () => {
	it('resolves from a plain .md file path', () => {
		const target = {
			sourcePath: 'Documents/proposal.md'
		};
		const paths = resolveDocumentPaths(target);

		assert.deepEqual(paths.storageType, 'single-file');
		assert.deepEqual(paths.sourcePath, 'Documents/proposal.md');
		assert.deepEqual(paths.metadataPath, 'Documents/proposal.rustshare.json');
		assert.deepEqual(paths.attachmentsPath, 'Documents/proposal.attachments');
		assert.deepEqual(paths.editorCachePath, 'Documents/proposal.editor.json');
		assert.deepEqual(paths.documentDir, 'Documents');
	});

	it('handles root-level files', () => {
		const target = {
			sourcePath: 'readme.md'
		};
		const paths = resolveDocumentPaths(target);

		assert.deepEqual(paths.storageType, 'single-file');
		assert.deepEqual(paths.sourcePath, 'readme.md');
		assert.deepEqual(paths.metadataPath, './readme.rustshare.json');
		assert.deepEqual(paths.attachmentsPath, './readme.attachments');
		assert.deepEqual(paths.documentDir, '.');
	});
});
