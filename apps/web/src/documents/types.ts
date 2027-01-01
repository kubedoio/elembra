// Selected document contracts from RustShare.
export type EditorMode = 'read' | 'edit';
export type AttachmentKind = 'image' | 'pdf' | 'document' | 'spreadsheet' | 'archive' | 'other';
export type DocumentStorageType = 'folder-backed' | 'single-file';
export interface RichMarkdownDocumentTarget {
	documentId?: string;
	applicationId?: string;
	rootPath?: string;
	sourcePath: string;
	metadataPath?: string;
	attachmentsPath?: string;
	mode?: EditorMode;
	allowRawMarkdown?: boolean;
}

/** Resolved paths for the two storage layouts */
export interface ResolvedDocumentPaths {
	storageType: DocumentStorageType;
	/** Path to the Markdown source file */
	sourcePath: string;
	/** Path to .rustshare.json metadata sidecar */
	metadataPath: string;
	/** Path to the attachments directory */
	attachmentsPath: string;
	/** Path to optional editor JSON cache */
	editorCachePath: string;
	/** Parent directory of the document */
	documentDir: string;
}
