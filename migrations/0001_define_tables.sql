CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE IF NOT EXISTS tracks (
    id BIGSERIAL PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT,
    thumbnail_id TEXT,
    play_count BIGINT NOT NULL DEFAULT 0,
    uploader_id BIGINT NOT NULL,
    upload_status VARCHAR(30) NOT NULL DEFAULT 'audio_not_uploaded',
    audio_id TEXT,
    duration_seconds BIGINT,
    raw_audio_id TEXT,
    is_visible BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_tracks_uploader
ON tracks (uploader_id);

CREATE INDEX idx_tracks_title_trgm
ON tracks USING GIN (title gin_trgm_ops);

CREATE TABLE IF NOT EXISTS categories (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);

INSERT INTO categories (name) VALUES
    ('Rock'),
    ('Alternative Rock'),
    ('Lo-Fi'),
    ('Spiritual'),
    ('Religious'),
    ('Hip-Hop'),
    ('Rap'),
    ('Country'),
    ('Jazz'),
    ('Disco');

CREATE TABLE IF NOT EXISTS track_categories (
    track_id BIGINT REFERENCES tracks (id) ON DELETE CASCADE,
    category_id BIGINT REFERENCES categories (id) ON DELETE CASCADE,
    UNIQUE (track_id, category_id)
);

CREATE TABLE IF NOT EXISTS track_likes (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    track_id BIGINT REFERENCES tracks (id) ON DELETE CASCADE,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    UNIQUE (track_id, user_id)
);

CREATE INDEX idx_track_likes
ON track_likes (user_id, track_id);

CREATE TABLE IF NOT EXISTS playlists (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    play_count BIGINT NOT NULL DEFAULT 0,
    is_visible BOOLEAN NOT NULL DEFAULT TRUE,
    uploader_id BIGINT NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_playlists_name_trgm
ON playlists USING GIN (name gin_trgm_ops);

CREATE TABLE IF NOT EXISTS playlist_likes (
    id BIGSERIAL PRIMARY KEY,
    playlist_id BIGINT REFERENCES playlists (id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    UNIQUE (playlist_id, user_id)
);

CREATE INDEX idx_playlist_likes
ON playlist_likes (user_id, playlist_id);

CREATE TABLE IF NOT EXISTS playlist_tracks (
    id BIGSERIAL PRIMARY KEY,
    playlist_id BIGINT REFERENCES playlists (id) ON DELETE CASCADE,
    track_id BIGINT REFERENCES tracks (id) ON DELETE CASCADE,
    UNIQUE (playlist_id, track_id)
);

CREATE TABLE IF NOT EXISTS listening_history (
    id BIGSERIAL PRIMARY KEY,
    user_id BIGINT NOT NULL,
    track_id BIGINT REFERENCES tracks (id) ON DELETE CASCADE
);

CREATE INDEX idx_listening_history
ON listening_history (user_id, track_id);