ALTER TABLE elembra.items ADD COLUMN search_vector tsvector NOT NULL DEFAULT ''::tsvector;
DO $$
BEGIN
    ALTER TABLE elembra.items NO FORCE ROW LEVEL SECURITY;
    ALTER TABLE elembra.items DISABLE ROW LEVEL SECURITY;
    ALTER TABLE elembra.versions NO FORCE ROW LEVEL SECURITY;
    ALTER TABLE elembra.versions DISABLE ROW LEVEL SECURITY;

    UPDATE elembra.items i SET search_vector=to_tsvector('simple', replace(i.name,'.',' ') || ' ' || coalesce(v.body,''))
    FROM elembra.versions v WHERE (i.tenant_id,i.id,i.revision)=(v.tenant_id,v.item,v.revision);
    UPDATE elembra.items SET search_vector=to_tsvector('simple', replace(name,'.',' ')) WHERE kind='folder';

    ALTER TABLE elembra.versions ENABLE ROW LEVEL SECURITY;
    ALTER TABLE elembra.versions FORCE ROW LEVEL SECURITY;
    ALTER TABLE elembra.items ENABLE ROW LEVEL SECURITY;
    ALTER TABLE elembra.items FORCE ROW LEVEL SECURITY;
END $$;
CREATE INDEX items_search ON elembra.items USING gin(search_vector);
