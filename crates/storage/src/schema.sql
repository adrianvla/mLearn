-- Everything a profile holds besides the learner history (events/). There are no upgrade
-- steps: change this file and the number in lib.rs together.
CREATE TABLE preferences (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, theme TEXT NOT NULL);
CREATE TABLE receipts (sequence INTEGER PRIMARY KEY AUTOINCREMENT, command_id TEXT NOT NULL UNIQUE, digest BLOB NOT NULL, revision INTEGER NOT NULL);
CREATE TABLE plugins (id TEXT PRIMARY KEY, manifest TEXT NOT NULL);
CREATE TABLE cues(source_id TEXT NOT NULL,cue_index INTEGER NOT NULL,start_ms INTEGER NOT NULL,end_ms INTEGER NOT NULL,text TEXT NOT NULL,PRIMARY KEY(source_id,cue_index));
CREATE TABLE sources(id TEXT PRIMARY KEY,document TEXT NOT NULL,touched REAL NOT NULL);
CREATE TABLE install_receipts(sequence INTEGER PRIMARY KEY AUTOINCREMENT,command_id TEXT NOT NULL UNIQUE,digest BLOB NOT NULL,outcome TEXT NOT NULL);
CREATE TABLE materials(
            id TEXT PRIMARY KEY,revision INTEGER NOT NULL,excluded INTEGER NOT NULL,
            content TEXT NOT NULL,package_id TEXT NOT NULL,target_id TEXT,source_id TEXT,
            exact_identity BLOB NOT NULL,capture_identity BLOB NOT NULL,search_text TEXT NOT NULL);
CREATE TABLE authored_media(id TEXT PRIMARY KEY,document TEXT NOT NULL);
CREATE TABLE material_assets(
            material_id TEXT NOT NULL REFERENCES materials(id),
            media_id TEXT NOT NULL REFERENCES authored_media(id),
            PRIMARY KEY(material_id,media_id));
CREATE TABLE capture_exclusions(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,excluded INTEGER NOT NULL,
            PRIMARY KEY(package_id,target_id));
CREATE TABLE material_receipts(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,item_id TEXT,
            revision INTEGER,reused INTEGER NOT NULL,duplicate_ids TEXT NOT NULL);
CREATE TABLE review_sessions(
            id TEXT PRIMARY KEY,projection TEXT NOT NULL,touched INTEGER NOT NULL,
            last_encounter TEXT,suspended TEXT);
CREATE TABLE review_work(
            session_id TEXT NOT NULL REFERENCES review_sessions(id),work_id TEXT NOT NULL,
            position INTEGER NOT NULL,admission TEXT NOT NULL,admitted INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(session_id,work_id),UNIQUE(session_id,position));
CREATE TABLE review_encounters(
            id TEXT PRIMARY KEY,session_id TEXT NOT NULL REFERENCES review_sessions(id),
            work_id TEXT NOT NULL,projection TEXT NOT NULL,
            answer TEXT,conditions TEXT);
CREATE TABLE review_receipts(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,session_id TEXT NOT NULL,
            revision INTEGER NOT NULL);
CREATE TABLE documents(
            id TEXT PRIMARY KEY,record TEXT NOT NULL,digest BLOB NOT NULL,touched REAL NOT NULL);
CREATE TABLE document_resources(
            source_id TEXT NOT NULL REFERENCES documents(id),resource_id TEXT NOT NULL,
            location TEXT NOT NULL,PRIMARY KEY(source_id,resource_id));
CREATE TABLE document_blocks(
            source_id TEXT NOT NULL,resource TEXT NOT NULL,block_id TEXT NOT NULL,
            ordinal INTEGER NOT NULL,payload_bytes INTEGER NOT NULL,block TEXT NOT NULL,
            PRIMARY KEY(source_id,resource,block_id),UNIQUE(source_id,ordinal),
            FOREIGN KEY(source_id,resource) REFERENCES document_resources(source_id,resource_id));
CREATE TABLE document_navigation(
            source_id TEXT NOT NULL REFERENCES documents(id),ordinal INTEGER NOT NULL,
            resource TEXT NOT NULL,block_id TEXT NOT NULL,navigation TEXT NOT NULL,
            PRIMARY KEY(source_id,ordinal),
            FOREIGN KEY(source_id,resource,block_id)
                REFERENCES document_blocks(source_id,resource,block_id));
CREATE TABLE ocr_jobs(
            sequence INTEGER PRIMARY KEY AUTOINCREMENT,request_id TEXT NOT NULL UNIQUE,
            request TEXT NOT NULL,plan TEXT NOT NULL,base_revision INTEGER,
            state TEXT NOT NULL CHECK(state IN ('pending','cancelled','completed')),
            result_digest BLOB,revision INTEGER);
CREATE TABLE ocr_pages(
            source_id TEXT NOT NULL,resource_id TEXT NOT NULL,revision INTEGER NOT NULL,
            page TEXT NOT NULL,evidence TEXT NOT NULL,
            PRIMARY KEY(source_id,resource_id,revision),
            FOREIGN KEY(source_id,resource_id) REFERENCES document_resources(source_id,resource_id));
CREATE TABLE ocr_corrections(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,source_id TEXT NOT NULL,
            resource_id TEXT NOT NULL,revision INTEGER NOT NULL);
CREATE TABLE image_reader_settings(
            source_id TEXT PRIMARY KEY REFERENCES documents(id),settings TEXT NOT NULL);
CREATE TABLE document_pages(
            source_id TEXT NOT NULL,page_index INTEGER NOT NULL,
            resource_id TEXT NOT NULL,block_id TEXT NOT NULL,
            PRIMARY KEY(source_id,page_index),
            FOREIGN KEY(source_id,resource_id,block_id)
                REFERENCES document_blocks(source_id,resource,block_id));
CREATE TABLE ocr_cancellations(
            sequence INTEGER PRIMARY KEY AUTOINCREMENT,request_id TEXT NOT NULL UNIQUE);
CREATE TABLE conversation_contacts(id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=12288));
CREATE TABLE conversations(id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),direct_key TEXT UNIQUE);
CREATE TABLE conversation_participants(conversation_id TEXT NOT NULL REFERENCES conversations(id),contact_id TEXT NOT NULL REFERENCES conversation_contacts(id),PRIMARY KEY(conversation_id,contact_id));
CREATE TABLE conversation_drafts(conversation_id TEXT PRIMARY KEY REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=16384));
CREATE TABLE conversation_messages(id TEXT PRIMARY KEY,conversation_id TEXT NOT NULL REFERENCES conversations(id),sequence INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=32768),UNIQUE(conversation_id,sequence));
CREATE TABLE conversation_message_versions(message_id TEXT NOT NULL REFERENCES conversation_messages(id),revision INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=32768),PRIMARY KEY(message_id,revision));
CREATE TABLE conversation_generations(id TEXT PRIMARY KEY,conversation_id TEXT NOT NULL REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),active INTEGER NOT NULL CHECK(active IN (0,1)),delta_sequence INTEGER NOT NULL DEFAULT 0,trace_sequence INTEGER NOT NULL DEFAULT 0);
CREATE TABLE conversation_generation_inputs(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),message_id TEXT NOT NULL REFERENCES conversation_messages(id),revision INTEGER NOT NULL,PRIMARY KEY(generation_id,message_id));
CREATE TABLE conversation_generation_contacts(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),contact_id TEXT NOT NULL REFERENCES conversation_contacts(id),revision INTEGER NOT NULL,PRIMARY KEY(generation_id,contact_id));
CREATE TABLE conversation_traces(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),sequence INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),PRIMARY KEY(generation_id,sequence));
CREATE TABLE conversation_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,result TEXT NOT NULL CHECK(length(CAST(result AS BLOB))<=65536));
CREATE TABLE conversation_worker_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,generation_id TEXT NOT NULL REFERENCES conversation_generations(id));
CREATE TABLE conversation_provider(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);
CREATE TABLE view_preferences(id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, inline_level_scale TEXT, star_collapse TEXT NOT NULL DEFAULT 'auto' CHECK(star_collapse IN ('auto','always','never')), inline_level_scale_chosen INTEGER NOT NULL DEFAULT 0 CHECK(inline_level_scale_chosen IN (0,1)));
CREATE TABLE view_preference_receipts(sequence INTEGER PRIMARY KEY AUTOINCREMENT, command_id TEXT NOT NULL UNIQUE, digest BLOB NOT NULL, revision INTEGER NOT NULL);
CREATE TABLE collection_catalogs(
            package_id TEXT PRIMARY KEY,revision TEXT NOT NULL,description TEXT NOT NULL,
            total INTEGER NOT NULL,processed INTEGER NOT NULL, package_cursor TEXT);
CREATE TABLE collection_targets(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,ordinal INTEGER NOT NULL,
            document TEXT NOT NULL,search_text TEXT NOT NULL,sort_label TEXT NOT NULL,
            entity_kind TEXT NOT NULL,
            PRIMARY KEY(package_id,target_id),UNIQUE(package_id,ordinal),
            FOREIGN KEY(package_id) REFERENCES collection_catalogs(package_id) ON DELETE CASCADE);
CREATE TABLE collection_capabilities(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,capability TEXT NOT NULL,link TEXT NOT NULL,
            PRIMARY KEY(package_id,target_id,capability),
            FOREIGN KEY(package_id,target_id) REFERENCES collection_targets(package_id,target_id) ON DELETE CASCADE);
CREATE TABLE collection_scopes(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,scope_id TEXT NOT NULL,
            PRIMARY KEY(package_id,target_id,scope_id),
            FOREIGN KEY(package_id,target_id) REFERENCES collection_targets(package_id,target_id) ON DELETE CASCADE);
CREATE TABLE collection_levels(
            package_id TEXT NOT NULL,target_id TEXT NOT NULL,scale_id TEXT NOT NULL,level TEXT NOT NULL,
            PRIMARY KEY(package_id,target_id,scale_id,level),
            FOREIGN KEY(package_id,target_id) REFERENCES collection_targets(package_id,target_id) ON DELETE CASCADE);
CREATE TABLE collection_revision(id INTEGER PRIMARY KEY CHECK(id=1),revision INTEGER NOT NULL);
CREATE TABLE collection_selections(
            id TEXT PRIMARY KEY,digest BLOB NOT NULL,document TEXT);
CREATE TABLE collection_selection_entries(
            selection_id TEXT NOT NULL REFERENCES collection_selections(id),
            item_id TEXT NOT NULL,package_id TEXT NOT NULL,package_revision TEXT,
            material_revision INTEGER,
            PRIMARY KEY(selection_id,item_id));
CREATE TABLE material_removals(id TEXT PRIMARY KEY,revision INTEGER NOT NULL);
CREATE TABLE material_bulk_jobs(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,
            selection_id TEXT NOT NULL REFERENCES collection_selections(id),
            retained INTEGER NOT NULL,document TEXT NOT NULL);
CREATE TABLE material_bulk_pending(
            command_id TEXT NOT NULL REFERENCES material_bulk_jobs(command_id),
            item_id TEXT NOT NULL,PRIMARY KEY(command_id,item_id));
CREATE TABLE material_bulk_results(
            command_id TEXT NOT NULL REFERENCES material_bulk_jobs(command_id),
            item_id TEXT NOT NULL,state TEXT NOT NULL,outcome TEXT NOT NULL, label TEXT,
            PRIMARY KEY(command_id,item_id));
CREATE TABLE material_proposals(
            id TEXT PRIMARY KEY,package_id TEXT NOT NULL,pending INTEGER NOT NULL,
            document TEXT NOT NULL);
CREATE TABLE material_proposal_receipts(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,proposal_id TEXT NOT NULL,
            document TEXT NOT NULL);
CREATE TABLE material_generations(
            id TEXT PRIMARY KEY REFERENCES conversation_generations(id),document TEXT NOT NULL);
CREATE TABLE review_captures(
            encounter_id TEXT PRIMARY KEY REFERENCES review_encounters(id),
            id TEXT NOT NULL UNIQUE,command_id TEXT NOT NULL UNIQUE,
            response TEXT NOT NULL,outcome TEXT NOT NULL,conditions TEXT NOT NULL);
CREATE TABLE review_disclosures(
            encounter_id TEXT NOT NULL REFERENCES review_encounters(id),
            link TEXT NOT NULL,kind TEXT NOT NULL,
            PRIMARY KEY(encounter_id,link,kind));
CREATE TABLE review_collection_scopes(
            session_id TEXT PRIMARY KEY REFERENCES review_sessions(id),
            selection_id TEXT NOT NULL,after_id TEXT NOT NULL,exhausted INTEGER NOT NULL);
CREATE TABLE conversation_worlds(conversation_id TEXT PRIMARY KEY REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=16384));
CREATE TABLE speech_provider(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192));
CREATE TABLE speech_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL);
CREATE TABLE exchange_origins(
            origin TEXT PRIMARY KEY,format TEXT NOT NULL,material_id TEXT NOT NULL,
            imported_revision INTEGER NOT NULL,peer_modified INTEGER,
            payload TEXT NOT NULL CHECK(length(CAST(payload AS BLOB))<=65536),imported_at INTEGER NOT NULL);
CREATE TABLE exchange_reviews(
            origin TEXT NOT NULL,review_id TEXT NOT NULL,material_id TEXT NOT NULL,
            answered_at INTEGER NOT NULL,rating INTEGER NOT NULL,interval_days INTEGER NOT NULL,
            duration_ms INTEGER NOT NULL,PRIMARY KEY(origin,review_id));
CREATE TABLE external_memberships(
            material_id TEXT NOT NULL,provider_id TEXT NOT NULL,label TEXT NOT NULL,remote_id TEXT NOT NULL,
            PRIMARY KEY(material_id,provider_id));
CREATE TABLE anki_settings(id INTEGER PRIMARY KEY CHECK(id=1),
            data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192));
CREATE TABLE exchange_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL);
CREATE TABLE plan_goals(
            package_id TEXT NOT NULL,outcome_id TEXT NOT NULL,document TEXT NOT NULL,
            PRIMARY KEY(package_id,outcome_id));
CREATE TABLE plan_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL);
CREATE TABLE assessment_runs(
            session_id TEXT PRIMARY KEY REFERENCES review_sessions(id),outcome TEXT NOT NULL,
            pools TEXT NOT NULL,started_at INTEGER NOT NULL);
CREATE TABLE assessment_pauses(
            session_id TEXT NOT NULL REFERENCES assessment_runs(session_id),
            paused_at INTEGER NOT NULL,resumed_at INTEGER,PRIMARY KEY(session_id,paused_at));
CREATE TABLE device_peers(
            id TEXT PRIMARY KEY, secret BLOB NOT NULL CHECK(length(secret)=32),
            joined INTEGER NOT NULL CHECK(joined IN (0,1)), last_sync INTEGER);
CREATE TABLE device_relay(id INTEGER PRIMARY KEY CHECK(id=1), address TEXT NOT NULL);
CREATE TABLE device_journal(
            sequence INTEGER PRIMARY KEY, kind TEXT NOT NULL, command_id TEXT NOT NULL,
            payload TEXT NOT NULL, clock INTEGER NOT NULL, target TEXT, origin TEXT,
            UNIQUE(kind, command_id));
CREATE TABLE device_conflicts(
            command_id TEXT PRIMARY KEY, kind TEXT NOT NULL, reason TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE managed_accounts(
          id TEXT PRIMARY KEY,issuer TEXT NOT NULL,subject TEXT NOT NULL,token TEXT NOT NULL,
          policy TEXT NOT NULL,detail INTEGER NOT NULL DEFAULT 0);
CREATE TABLE managed_assignments(
          account TEXT NOT NULL REFERENCES managed_accounts(id) ON DELETE CASCADE,
          assignment TEXT NOT NULL,material TEXT UNIQUE NOT NULL,definition TEXT NOT NULL,
          completed INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(account,assignment));
CREATE TABLE managed_attempts(
          material TEXT NOT NULL REFERENCES managed_assignments(material) ON DELETE CASCADE,
          attempt TEXT PRIMARY KEY,assessed INTEGER);
CREATE TABLE managed_outbox(
          sequence INTEGER PRIMARY KEY AUTOINCREMENT,command TEXT UNIQUE NOT NULL,
          material TEXT NOT NULL REFERENCES managed_assignments(material) ON DELETE CASCADE,
          summary TEXT NOT NULL,detail TEXT);
CREATE TABLE device_held(
            sequence INTEGER PRIMARY KEY, peer TEXT NOT NULL, kind TEXT NOT NULL, command_id TEXT NOT NULL,
            entry TEXT NOT NULL, reason TEXT NOT NULL, at INTEGER NOT NULL,
            UNIQUE(kind, command_id));
CREATE TABLE device_pieces(
            peer TEXT NOT NULL, id TEXT NOT NULL, position INTEGER NOT NULL, data TEXT NOT NULL,
            PRIMARY KEY(peer, id, position));
CREATE TABLE device_positions(
            peer TEXT NOT NULL, relay INTEGER NOT NULL, source TEXT NOT NULL, sequence INTEGER NOT NULL,
            PRIMARY KEY(peer, relay, source));
CREATE TABLE profile_restores(copy TEXT NOT NULL);
CREATE INDEX cues_time ON cues(source_id,start_ms);
CREATE INDEX materials_target ON materials(package_id,target_id,id);
CREATE INDEX materials_exact ON materials(exact_identity,id);
CREATE INDEX materials_capture ON materials(capture_identity,id);
CREATE INDEX materials_source ON materials(source_id,id);
CREATE INDEX material_assets_media ON material_assets(media_id,material_id);
CREATE INDEX review_encounter_work ON review_encounters(session_id,work_id);
CREATE INDEX review_work_material ON review_work(json_extract(admission,'$.materialId'),session_id);
CREATE INDEX documents_recent ON documents(touched DESC,id);
CREATE UNIQUE INDEX ocr_single_admission ON ocr_jobs(state) WHERE state='pending';
CREATE INDEX document_pages_resource ON document_pages(source_id,resource_id);
CREATE UNIQUE INDEX conversation_one_active ON conversation_generations(conversation_id) WHERE active=1;
CREATE INDEX collection_targets_label ON collection_targets(package_id,sort_label,target_id);
CREATE INDEX collection_targets_kind ON collection_targets(package_id,entity_kind,target_id);
CREATE INDEX collection_scopes_membership ON collection_scopes(package_id,scope_id,target_id);
CREATE INDEX collection_levels_membership ON collection_levels(package_id,scale_id,level,target_id);
CREATE INDEX review_work_media ON review_work(json_extract(admission,'$.probe.requiredMedia'));
CREATE INDEX material_bulk_selection ON material_bulk_jobs(selection_id,retained);
CREATE INDEX material_proposals_scope ON material_proposals(package_id,pending,id);
CREATE INDEX material_proposals_pending ON material_proposals(pending,id);
CREATE INDEX review_disclosure_key
            ON review_disclosures(link,encounter_id);
CREATE INDEX review_collection_selection
            ON review_collection_scopes(selection_id);
CREATE INDEX exchange_origins_material ON exchange_origins(material_id,origin);
CREATE INDEX exchange_reviews_material ON exchange_reviews(material_id,answered_at);
CREATE UNIQUE INDEX external_memberships_remote ON external_memberships(provider_id,remote_id);
CREATE INDEX decision_unfinished_sessions ON review_sessions(touched DESC,id)
            WHERE json_extract(projection,'$.state') IN ('active','paused','unavailable');
CREATE INDEX device_journal_target ON device_journal(target, clock, command_id) WHERE target IS NOT NULL;
CREATE INDEX device_journal_clock ON device_journal(clock);
CREATE INDEX managed_scope ON managed_attempts(material);
CREATE INDEX managed_queue ON managed_outbox(material);
CREATE INDEX review_encounter_answer ON review_encounters(answer);
CREATE INDEX collection_capability_link ON collection_capabilities(link);
CREATE INDEX review_receipts_session ON review_receipts(session_id, revision);
CREATE TRIGGER collection_material_insert AFTER INSERT ON materials
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_material_update AFTER UPDATE ON materials
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_material_delete AFTER DELETE ON materials
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_exclusion_insert AFTER INSERT ON capture_exclusions
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_exclusion_update AFTER UPDATE ON capture_exclusions
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_exclusion_delete AFTER DELETE ON capture_exclusions
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_schedule_insert AFTER INSERT ON review_schedules
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_schedule_update AFTER UPDATE ON review_schedules
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_schedule_delete AFTER DELETE ON review_schedules
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_catalog_insert AFTER INSERT ON collection_catalogs
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_catalog_update AFTER UPDATE ON collection_catalogs
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_catalog_delete AFTER DELETE ON collection_catalogs
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
INSERT INTO conversation_provider VALUES(1,'{"revision":0,"endpoint":"","model":"","sessionCredentialReady":false}');
INSERT INTO view_preferences VALUES(1,0,NULL,'auto',0);
INSERT INTO collection_revision VALUES(1,0);
INSERT INTO speech_provider VALUES(1,'{"revision":0,"endpoint":"","synthesisModel":"","transcriptionModel":"","voice":"","sessionCredentialReady":false}');
INSERT INTO anki_settings VALUES(1,'{"revision":0,"endpoint":"","deck":"","noteType":"Basic","phraseField":"Front","readingField":"","meaningField":"Back"}');
