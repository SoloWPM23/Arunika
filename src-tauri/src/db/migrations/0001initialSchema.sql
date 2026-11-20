-- Skema awal Arunika (Schema.md bagian 3). chunkVectors dibuat terpisah oleh vectorTable.rs.

CREATE TABLE settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL CHECK (json_valid(value)),
  updatedAt  INTEGER NOT NULL
);

CREATE TABLE notebooks (
  id                   TEXT PRIMARY KEY,
  title                TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  isPinned             INTEGER NOT NULL DEFAULT 0 CHECK (isPinned IN (0, 1)),
  chatStyle            TEXT NOT NULL DEFAULT 'default'
                       CHECK (chatStyle IN ('default', 'learningGuide', 'custom')),
  chatCustomPrompt     TEXT,
  chatResponseLength   TEXT NOT NULL DEFAULT 'default'
                       CHECK (chatResponseLength IN ('shorter', 'default', 'longer')),
  outputLanguage       TEXT NOT NULL DEFAULT 'en',
  createdAt            INTEGER NOT NULL,
  updatedAt            INTEGER NOT NULL,
  lastOpenedAt         INTEGER
);

CREATE INDEX notebooksLastOpenedIdx ON notebooks (lastOpenedAt DESC);

CREATE TABLE sources (
  id                 TEXT PRIMARY KEY,
  notebookId         TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  kind               TEXT NOT NULL
                     CHECK (kind IN ('pdf', 'docx', 'txt', 'markdown', 'epub', 'html', 'pastedText', 'note')),
  title              TEXT NOT NULL,
  originalFileName   TEXT,
  storedFileName     TEXT NOT NULL,
  byteSize           INTEGER NOT NULL,
  contentHash        TEXT NOT NULL,
  pageCount          INTEGER,
  status             TEXT NOT NULL DEFAULT 'pending'
                     CHECK (status IN ('pending', 'extracting', 'embedding', 'summarizing', 'ready', 'failed')),
  errorKind          TEXT,
  errorMessage       TEXT,
  isSelected         INTEGER NOT NULL DEFAULT 1 CHECK (isSelected IN (0, 1)),
  guideSummary       TEXT,
  guideTopics        TEXT CHECK (guideTopics IS NULL OR json_valid(guideTopics)),
  embeddingModel     TEXT,
  originNoteId       TEXT REFERENCES notes (id) ON DELETE SET NULL,
  createdAt          INTEGER NOT NULL,
  updatedAt          INTEGER NOT NULL,
  UNIQUE (notebookId, contentHash)
);

CREATE INDEX sourcesNotebookIdx ON sources (notebookId, createdAt);

CREATE TABLE sourceTexts (
  sourceId    TEXT PRIMARY KEY REFERENCES sources (id) ON DELETE CASCADE,
  markdown    TEXT NOT NULL,
  charCount   INTEGER NOT NULL,
  pageMap     TEXT CHECK (pageMap IS NULL OR json_valid(pageMap))
);

CREATE TABLE chunks (
  id           INTEGER PRIMARY KEY,
  sourceId     TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
  notebookId   TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  ordinal      INTEGER NOT NULL,
  text         TEXT NOT NULL,
  charStart    INTEGER NOT NULL,
  charEnd      INTEGER NOT NULL CHECK (charEnd > charStart),
  pageStart    INTEGER,
  pageEnd      INTEGER,
  headingPath  TEXT,
  tokenCount   INTEGER NOT NULL,
  UNIQUE (sourceId, ordinal)
);

CREATE INDEX chunksNotebookIdx ON chunks (notebookId);

CREATE VIRTUAL TABLE chunksFts USING fts5 (
  text,
  content = 'chunks',
  content_rowid = 'id',
  tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER chunksAfterInsert AFTER INSERT ON chunks BEGIN
  INSERT INTO chunksFts (rowid, text) VALUES (new.id, new.text);
END;

CREATE TRIGGER chunksAfterDelete AFTER DELETE ON chunks BEGIN
  INSERT INTO chunksFts (chunksFts, rowid, text) VALUES ('delete', old.id, old.text);
END;

CREATE TRIGGER chunksAfterUpdate AFTER UPDATE OF text ON chunks BEGIN
  INSERT INTO chunksFts (chunksFts, rowid, text) VALUES ('delete', old.id, old.text);
  INSERT INTO chunksFts (rowid, text) VALUES (new.id, new.text);
END;

CREATE TABLE chatMessages (
  id                   TEXT PRIMARY KEY,
  notebookId           TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  role                 TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
  content              TEXT NOT NULL,
  status               TEXT NOT NULL DEFAULT 'complete'
                       CHECK (status IN ('streaming', 'complete', 'cancelled', 'failed', 'notFound')),
  modelId              TEXT,
  durationMs           INTEGER,
  feedback             INTEGER NOT NULL DEFAULT 0 CHECK (feedback IN (-1, 0, 1)),
  suggestedQuestions   TEXT CHECK (suggestedQuestions IS NULL OR json_valid(suggestedQuestions)),
  errorKind            TEXT,
  createdAt            INTEGER NOT NULL
);

CREATE INDEX chatMessagesNotebookIdx ON chatMessages (notebookId, createdAt);

CREATE TABLE messageCitations (
  messageId     TEXT NOT NULL REFERENCES chatMessages (id) ON DELETE CASCADE,
  number        INTEGER NOT NULL,
  chunkId       INTEGER REFERENCES chunks (id) ON DELETE SET NULL,
  sourceTitle   TEXT NOT NULL,
  excerpt       TEXT NOT NULL,
  PRIMARY KEY (messageId, number)
);

CREATE TABLE notes (
  id                TEXT PRIMARY KEY,
  notebookId        TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  kind              TEXT NOT NULL CHECK (kind IN ('manual', 'savedResponse')),
  title             TEXT NOT NULL,
  contentMarkdown   TEXT NOT NULL,
  originMessageId   TEXT REFERENCES chatMessages (id) ON DELETE SET NULL,
  createdAt         INTEGER NOT NULL,
  updatedAt         INTEGER NOT NULL
);

CREATE INDEX notesNotebookIdx ON notes (notebookId, updatedAt DESC);

CREATE TABLE noteCitations (
  noteId        TEXT NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
  number        INTEGER NOT NULL,
  chunkId       INTEGER REFERENCES chunks (id) ON DELETE SET NULL,
  sourceTitle   TEXT NOT NULL,
  excerpt       TEXT NOT NULL,
  PRIMARY KEY (noteId, number)
);

CREATE TABLE studioOutputs (
  id                TEXT PRIMARY KEY,
  notebookId        TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  type              TEXT NOT NULL CHECK (type IN ('report', 'flashcards', 'quiz', 'mindMap')),
  subtype           TEXT CHECK (subtype IS NULL OR subtype IN ('briefingDoc', 'studyGuide', 'custom')),
  title             TEXT NOT NULL,
  status            TEXT NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'ready', 'failed', 'cancelled')),
  options           TEXT NOT NULL CHECK (json_valid(options)),
  contentMarkdown   TEXT,
  contentJson       TEXT CHECK (contentJson IS NULL OR json_valid(contentJson)),
  modelId           TEXT,
  outputLanguage    TEXT NOT NULL,
  errorKind         TEXT,
  errorMessage      TEXT,
  createdAt         INTEGER NOT NULL,
  completedAt       INTEGER,
  CHECK ((type = 'report') = (subtype IS NOT NULL))
);

CREATE INDEX studioOutputsNotebookIdx ON studioOutputs (notebookId, createdAt DESC);

CREATE TABLE studioOutputSources (
  studioOutputId   TEXT NOT NULL REFERENCES studioOutputs (id) ON DELETE CASCADE,
  sourceId         TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
  PRIMARY KEY (studioOutputId, sourceId)
);

CREATE TABLE studioCitations (
  studioOutputId   TEXT NOT NULL REFERENCES studioOutputs (id) ON DELETE CASCADE,
  number           INTEGER NOT NULL,
  chunkId          INTEGER REFERENCES chunks (id) ON DELETE SET NULL,
  sourceTitle      TEXT NOT NULL,
  excerpt          TEXT NOT NULL,
  PRIMARY KEY (studioOutputId, number)
);

CREATE TABLE flashcardStates (
  studioOutputId   TEXT NOT NULL REFERENCES studioOutputs (id) ON DELETE CASCADE,
  cardIndex        INTEGER NOT NULL,
  status           TEXT NOT NULL CHECK (status IN ('known', 'unknown')),
  updatedAt        INTEGER NOT NULL,
  PRIMARY KEY (studioOutputId, cardIndex)
);

CREATE TABLE quizAttempts (
  id               TEXT PRIMARY KEY,
  studioOutputId   TEXT NOT NULL REFERENCES studioOutputs (id) ON DELETE CASCADE,
  startedAt        INTEGER NOT NULL,
  completedAt      INTEGER
);

CREATE INDEX quizAttemptsOutputIdx ON quizAttempts (studioOutputId, startedAt DESC);

CREATE TABLE quizAnswers (
  attemptId       TEXT NOT NULL REFERENCES quizAttempts (id) ON DELETE CASCADE,
  questionIndex   INTEGER NOT NULL,
  selectedIndex   INTEGER NOT NULL CHECK (selectedIndex BETWEEN 0 AND 3),
  isCorrect       INTEGER NOT NULL CHECK (isCorrect IN (0, 1)),
  answeredAt      INTEGER NOT NULL,
  PRIMARY KEY (attemptId, questionIndex)
);

CREATE TABLE studioPresets (
  notebookId   TEXT NOT NULL REFERENCES notebooks (id) ON DELETE CASCADE,
  type         TEXT NOT NULL CHECK (type IN ('report', 'flashcards', 'quiz', 'mindMap')),
  options      TEXT NOT NULL CHECK (json_valid(options)),
  updatedAt    INTEGER NOT NULL,
  PRIMARY KEY (notebookId, type)
);

CREATE TABLE jobs (
  id               TEXT PRIMARY KEY,
  kind             TEXT NOT NULL
                   CHECK (kind IN ('ingestSource', 'reindexSource', 'generateStudio')),
  notebookId       TEXT REFERENCES notebooks (id) ON DELETE CASCADE,
  sourceId         TEXT REFERENCES sources (id) ON DELETE CASCADE,
  studioOutputId   TEXT REFERENCES studioOutputs (id) ON DELETE CASCADE,
  status           TEXT NOT NULL DEFAULT 'queued'
                   CHECK (status IN ('queued', 'running', 'succeeded', 'failed', 'cancelled')),
  priority         INTEGER NOT NULL DEFAULT 0,
  stepState        TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(stepState)),
  progress         REAL NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 1),
  progressLabel    TEXT,
  attempts         INTEGER NOT NULL DEFAULT 0,
  maxAttempts      INTEGER NOT NULL DEFAULT 3,
  errorKind        TEXT,
  errorMessage     TEXT,
  createdAt        INTEGER NOT NULL,
  startedAt        INTEGER,
  finishedAt       INTEGER
);

CREATE INDEX jobsQueueIdx ON jobs (status, priority DESC, createdAt);
