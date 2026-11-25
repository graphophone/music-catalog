CREATE TABLE IF NOT EXISTS music (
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
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_music_uploader
ON music (uploader_id);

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

CREATE TABLE IF NOT EXISTS music_categories (
    music_id BIGINT REFERENCES music (id) ON DELETE CASCADE,
    category_id BIGINT REFERENCES categories (id) ON DELETE CASCADE,
    UNIQUE (music_id, category_id)
);

CREATE TABLE IF NOT EXISTS music_likes (
    user_id BIGINT NOT NULL,
    music_id BIGINT REFERENCES music (id) ON DELETE CASCADE,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    UNIQUE (user_id, music_id)
);

CREATE INDEX idx_music_likes
ON music_likes (music_id, created_at);

CREATE TABLE IF NOT EXISTS playlists (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    uploader_id BIGINT NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS playlist_likes (
    playlist_id BIGINT REFERENCES playlists (id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    UNIQUE (playlist_id, user_id)
);

CREATE INDEX idx_playlist_likes
ON playlist_likes (user_id, playlist_id, created_at);

CREATE TABLE IF NOT EXISTS playlist_music (
    id BIGINT PRIMARY KEY,
    playlist_id BIGINT REFERENCES playlists (id) ON DELETE CASCADE,
    music_id BIGINT REFERENCES music (id) ON DELETE CASCADE,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    UNIQUE (playlist_id, music_id)
);