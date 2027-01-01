ALTER TABLE elembra.accounts
  ADD COLUMN factor bytea,
  ADD COLUMN last_step bigint NOT NULL DEFAULT -1,
  ADD COLUMN recovery bytea[] NOT NULL DEFAULT '{}',
  ADD COLUMN issuer text,
  ADD COLUMN subject text,
  ADD CONSTRAINT mapped_identity CHECK ((issuer IS NULL) = (subject IS NULL)),
  ADD UNIQUE (tenant_id,issuer,subject);
CREATE TRIGGER invalidate_credentials AFTER UPDATE OF factor,issuer,subject ON elembra.accounts
FOR EACH ROW EXECUTE FUNCTION elembra.invalidate_sessions();
