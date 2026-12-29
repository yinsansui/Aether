CREATE TABLE annual_recap_blessings (
    id UUID PRIMARY KEY,
    year SMALLINT NOT NULL,
    user_id UUID NOT NULL,
    author_name TEXT NOT NULL,
    is_anonymous BOOLEAN NOT NULL DEFAULT FALSE,
    content VARCHAR(40) NOT NULL CHECK (char_length(content) BETWEEN 1 AND 20),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_annual_recap_blessings_year_created
    ON annual_recap_blessings (year, created_at DESC, id DESC);
CREATE INDEX idx_annual_recap_blessings_year_user_created
    ON annual_recap_blessings (year, user_id, created_at DESC);
