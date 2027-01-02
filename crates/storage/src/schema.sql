-- Everything a profile holds besides the learner history (events/). There are no upgrade
-- steps: change this file and the number in lib.rs together.
CREATE TABLE preferences (id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, theme TEXT NOT NULL);
CREATE TABLE receipts (sequence INTEGER PRIMARY KEY AUTOINCREMENT, command_id TEXT NOT NULL UNIQUE, digest BLOB NOT NULL, revision INTEGER NOT NULL);
CREATE TABLE packages (id TEXT PRIMARY KEY, manifest TEXT NOT NULL);
CREATE TABLE cues(source_id TEXT NOT NULL,cue_index INTEGER NOT NULL,start_ms INTEGER NOT NULL,end_ms INTEGER NOT NULL,text TEXT NOT NULL,PRIMARY KEY(source_id,cue_index));
CREATE TABLE sources(id TEXT PRIMARY KEY,document TEXT NOT NULL,touched REAL NOT NULL);
CREATE TABLE install_receipts(sequence INTEGER PRIMARY KEY AUTOINCREMENT,command_id TEXT NOT NULL UNIQUE,digest BLOB NOT NULL,outcome TEXT NOT NULL);
CREATE TABLE materials(
            id TEXT PRIMARY KEY,revision INTEGER NOT NULL,excluded INTEGER NOT NULL,
            content TEXT NOT NULL,package_id TEXT NOT NULL,item_id TEXT,source_id TEXT,
            exact_identity BLOB NOT NULL,capture_identity BLOB NOT NULL,search_text TEXT NOT NULL);
-- A row means that the file is on this device.
CREATE TABLE authored_media(id TEXT PRIMARY KEY,document TEXT NOT NULL);
-- Files that received items use and another device still has to send.
CREATE TABLE awaited_media(id TEXT PRIMARY KEY,document TEXT NOT NULL);
-- The item is there, or was removed and can still be restored. media_id is in one of the two
-- tables above.
CREATE TABLE material_assets(
            material_id TEXT NOT NULL,
            media_id TEXT NOT NULL,
            PRIMARY KEY(material_id,media_id));
CREATE TABLE capture_exclusions(
            package_id TEXT NOT NULL,item_id TEXT NOT NULL,excluded INTEGER NOT NULL,
            PRIMARY KEY(package_id,item_id));
CREATE TABLE material_receipts(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,material_id TEXT,
            revision INTEGER,reused INTEGER NOT NULL,duplicate_ids TEXT NOT NULL);
CREATE TABLE review_sessions(
            id TEXT PRIMARY KEY,projection TEXT NOT NULL,touched INTEGER NOT NULL,
            suspended TEXT,
            -- It can go on, a question is open in it, and the language it is about if that is said.
            is_open INTEGER NOT NULL,is_asking INTEGER NOT NULL,package_id TEXT);
CREATE TABLE review_work(
            session_id TEXT NOT NULL REFERENCES review_sessions(id),work_id TEXT NOT NULL,
            position INTEGER NOT NULL,admission TEXT NOT NULL,admitted INTEGER NOT NULL DEFAULT 0,
            -- The Material it is about, and the recording it cannot be asked without.
            material_id TEXT,media_id TEXT,
            PRIMARY KEY(session_id,work_id),UNIQUE(session_id,position));
CREATE TABLE review_encounters(
            id TEXT PRIMARY KEY,session_id TEXT NOT NULL REFERENCES review_sessions(id),
            work_id TEXT NOT NULL,projection TEXT NOT NULL,answer TEXT,
            asked_at INTEGER NOT NULL,revealed_at INTEGER,before TEXT,pick TEXT,given_away TEXT,
            mixed INTEGER NOT NULL DEFAULT 0);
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
CREATE TABLE characters(id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=12288),picture TEXT);
CREATE TABLE conversations(id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),direct_key TEXT UNIQUE);
CREATE TABLE conversation_participants(conversation_id TEXT NOT NULL REFERENCES conversations(id),character_id TEXT NOT NULL REFERENCES characters(id),PRIMARY KEY(conversation_id,character_id));
CREATE TABLE conversation_drafts(conversation_id TEXT PRIMARY KEY REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=16384));
CREATE TABLE conversation_messages(id TEXT PRIMARY KEY,conversation_id TEXT NOT NULL REFERENCES conversations(id),sequence INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=32768),UNIQUE(conversation_id,sequence));
CREATE TABLE conversation_message_versions(message_id TEXT NOT NULL REFERENCES conversation_messages(id),revision INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=32768),PRIMARY KEY(message_id,revision));
CREATE TABLE conversation_generations(id TEXT PRIMARY KEY,conversation_id TEXT NOT NULL REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),active INTEGER NOT NULL CHECK(active IN (0,1)),delta_sequence INTEGER NOT NULL DEFAULT 0,trace_sequence INTEGER NOT NULL DEFAULT 0);
CREATE TABLE conversation_generation_inputs(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),message_id TEXT NOT NULL REFERENCES conversation_messages(id),revision INTEGER NOT NULL,PRIMARY KEY(generation_id,message_id));
CREATE TABLE conversation_generation_characters(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),character_id TEXT NOT NULL REFERENCES characters(id),revision INTEGER NOT NULL,PRIMARY KEY(generation_id,character_id));
CREATE TABLE conversation_traces(generation_id TEXT NOT NULL REFERENCES conversation_generations(id),sequence INTEGER NOT NULL,data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192),PRIMARY KEY(generation_id,sequence));
CREATE TABLE conversation_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,result TEXT NOT NULL CHECK(length(CAST(result AS BLOB))<=65536));
CREATE TABLE conversation_worker_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,generation_id TEXT NOT NULL REFERENCES conversation_generations(id));
CREATE TABLE conversation_provider(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);
CREATE TABLE view_preferences(id INTEGER PRIMARY KEY CHECK(id=1), revision INTEGER NOT NULL, inline_level_scale TEXT, star_collapse TEXT NOT NULL DEFAULT 'auto' CHECK(star_collapse IN ('auto','always','never')), inline_level_scale_chosen INTEGER NOT NULL DEFAULT 0 CHECK(inline_level_scale_chosen IN (0,1)), learning_language TEXT CHECK(length(learning_language) BETWEEN 1 AND 128), page_rail INTEGER NOT NULL DEFAULT 1 CHECK(page_rail IN (0,1)), interface_language TEXT CHECK(length(interface_language) BETWEEN 2 AND 35));
-- What the learner chose to see around words. Without a row the environment decides.
CREATE TABLE word_marks(environment TEXT NOT NULL,mark TEXT NOT NULL,shown INTEGER NOT NULL CHECK(shown IN (0,1)),PRIMARY KEY(environment,mark)) WITHOUT ROWID;
CREATE TABLE view_preference_receipts(sequence INTEGER PRIMARY KEY AUTOINCREMENT, command_id TEXT NOT NULL UNIQUE, digest BLOB NOT NULL, revision INTEGER NOT NULL);
CREATE TABLE ability(
            package TEXT NOT NULL,id TEXT NOT NULL,label TEXT NOT NULL,kind TEXT NOT NULL,
            end TEXT NOT NULL,PRIMARY KEY(package,id)) WITHOUT ROWID;
CREATE TABLE item_lists(
            package_id TEXT PRIMARY KEY,revision TEXT NOT NULL,description TEXT NOT NULL,
            total INTEGER NOT NULL,processed INTEGER NOT NULL, package_cursor TEXT);
CREATE TABLE listed_items(
            package_id TEXT NOT NULL,item_id TEXT NOT NULL,ordinal INTEGER NOT NULL,
            document TEXT NOT NULL,search_text TEXT NOT NULL,sort_label TEXT NOT NULL,
            item_kind TEXT NOT NULL,per_million REAL,links INTEGER NOT NULL,
            PRIMARY KEY(package_id,item_id),UNIQUE(package_id,ordinal),
            FOREIGN KEY(package_id) REFERENCES item_lists(package_id) ON DELETE CASCADE);
CREATE TABLE listed_abilities(
            package_id TEXT NOT NULL,item_id TEXT NOT NULL,ability TEXT NOT NULL,link TEXT NOT NULL,
            asked INTEGER NOT NULL,
            PRIMARY KEY(package_id,item_id,ability),
            FOREIGN KEY(package_id,item_id) REFERENCES listed_items(package_id,item_id) ON DELETE CASCADE);
-- Every link something is known about, with its item. A list names one link of a word for each
-- ability. Another one, such as a second meaning, belongs to the word its answer was about.
-- It starts from the states, because a list can have many times as many links.
CREATE VIEW known_links AS
            SELECT s.link,s.now,s.answer,s.said,o.package_id,o.item_id,o.asked,0 AS is_other
             FROM state s CROSS JOIN listed_abilities o WHERE o.link=s.link
            UNION ALL SELECT s.link,s.now,s.answer,s.said,a.package,a.about,1,1
             FROM state s CROSS JOIN result r CROSS JOIN answered a
             WHERE NOT EXISTS(SELECT 1 FROM listed_abilities l WHERE l.link=s.link)
               AND r.link=s.link AND a.id=r.id AND a.about IS NOT NULL;
CREATE TABLE collection_scopes(
            package_id TEXT NOT NULL,item_id TEXT NOT NULL,scope_id TEXT NOT NULL,
            PRIMARY KEY(package_id,item_id,scope_id),
            FOREIGN KEY(package_id,item_id) REFERENCES listed_items(package_id,item_id) ON DELETE CASCADE);
CREATE TABLE collection_levels(
            package_id TEXT NOT NULL,item_id TEXT NOT NULL,scale_id TEXT NOT NULL,level TEXT NOT NULL,
            PRIMARY KEY(package_id,item_id,scale_id,level),
            FOREIGN KEY(package_id,item_id) REFERENCES listed_items(package_id,item_id) ON DELETE CASCADE);
CREATE TABLE collection_revision(id INTEGER PRIMARY KEY CHECK(id=1),revision INTEGER NOT NULL);
CREATE TABLE collection_selections(
            id TEXT PRIMARY KEY,digest BLOB NOT NULL,document TEXT);
CREATE TABLE collection_selection_entries(
            selection_id TEXT NOT NULL REFERENCES collection_selections(id),
            entry_id TEXT NOT NULL,package_id TEXT NOT NULL,package_revision TEXT,
            material_revision INTEGER,
            PRIMARY KEY(selection_id,entry_id));
-- An item that was removed. While content is kept here the removal can be taken back.
CREATE TABLE material_removals(
            id TEXT PRIMARY KEY,revision INTEGER NOT NULL,removed_at INTEGER,
            excluded INTEGER,content TEXT);
CREATE TABLE material_bulk_jobs(
            command_id TEXT PRIMARY KEY,digest BLOB NOT NULL,
            selection_id TEXT NOT NULL REFERENCES collection_selections(id),
            retained INTEGER NOT NULL,document TEXT NOT NULL);
CREATE TABLE material_bulk_pending(
            command_id TEXT NOT NULL REFERENCES material_bulk_jobs(command_id),
            entry_id TEXT NOT NULL,PRIMARY KEY(command_id,entry_id));
CREATE TABLE material_bulk_results(
            command_id TEXT NOT NULL REFERENCES material_bulk_jobs(command_id),
            entry_id TEXT NOT NULL,state TEXT NOT NULL,outcome TEXT NOT NULL, label TEXT,
            PRIMARY KEY(command_id,entry_id));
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
CREATE TABLE review_collection_scopes(
            session_id TEXT PRIMARY KEY REFERENCES review_sessions(id),
            selection_id TEXT NOT NULL,after_id TEXT NOT NULL,exhausted INTEGER NOT NULL);
CREATE TABLE room_scenes(conversation_id TEXT PRIMARY KEY REFERENCES conversations(id),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=16384));
CREATE TABLE speech_provider(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL CHECK(length(CAST(data AS BLOB))<=8192));
CREATE TABLE speech_receipts(command_id TEXT PRIMARY KEY,digest BLOB NOT NULL);
CREATE TABLE exchange_origins(
            origin TEXT PRIMARY KEY,format TEXT NOT NULL,material_id TEXT NOT NULL,
            imported_revision INTEGER NOT NULL,peer_modified INTEGER,
            read_n INTEGER NOT NULL DEFAULT 0,read_by TEXT NOT NULL DEFAULT '',
            payload TEXT NOT NULL CHECK(length(CAST(payload AS BLOB))<=65536),imported_at INTEGER NOT NULL,
            -- The device that sent it, or NULL.
            came TEXT);
CREATE TABLE external_memberships(
            material_id TEXT NOT NULL,provider_id TEXT NOT NULL,label TEXT NOT NULL,remote_id TEXT NOT NULL,
            PRIMARY KEY(material_id,provider_id));
-- What Anki gave, as it gave it. Cards and copied answers are worked out from it and can be
-- worked out again.
CREATE TABLE anki_kinds(id INTEGER PRIMARY KEY,name TEXT NOT NULL,look INTEGER NOT NULL);
-- The fields and fronts of a note type, each content once. A review keeps the ones it came with first.
CREATE TABLE anki_looks(
            id INTEGER PRIMARY KEY,kind INTEGER NOT NULL,document TEXT NOT NULL,UNIQUE(kind,document));
CREATE TABLE anki_decks(id INTEGER PRIMARY KEY,name TEXT NOT NULL);
CREATE TABLE anki_notes(
            id INTEGER PRIMARY KEY,kind INTEGER NOT NULL,deck INTEGER NOT NULL,guid TEXT NOT NULL,
            modified INTEGER NOT NULL,tags TEXT NOT NULL,fields TEXT NOT NULL,
            worked TEXT NOT NULL DEFAULT '');
CREATE TABLE anki_cards(id INTEGER PRIMARY KEY,note INTEGER NOT NULL,ord INTEGER NOT NULL,deck INTEGER NOT NULL);
CREATE TABLE anki_reviews(
            card INTEGER NOT NULL,id INTEGER NOT NULL,ease INTEGER NOT NULL,days INTEGER NOT NULL,
            ms INTEGER NOT NULL,look INTEGER NOT NULL,PRIMARY KEY(card,id)) WITHOUT ROWID;
-- How the notes of a type in a deck are read.
CREATE TABLE anki_layouts(
            kind INTEGER NOT NULL,deck INTEGER NOT NULL,
            document TEXT NOT NULL CHECK(length(CAST(document AS BLOB))<=65536),
            PRIMARY KEY(kind,deck)) WITHOUT ROWID;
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
            joined INTEGER NOT NULL CHECK(joined IN (0,1)), last_sync INTEGER,
            -- Through the relay: the run and number of the last message sent, and of the last one
            -- that arrived with none missing before it.
            run TEXT NOT NULL DEFAULT '',posted INTEGER NOT NULL DEFAULT 0,
            got_run TEXT NOT NULL DEFAULT '',got INTEGER NOT NULL DEFAULT 0);
-- What was left with the relay and is not confirmed: the last message of each part, and which
-- changes it brings. all_at is set when nothing else was left to send at that time.
CREATE TABLE device_unconfirmed(
            peer TEXT NOT NULL REFERENCES device_peers(id) ON DELETE CASCADE,number INTEGER NOT NULL,
            source TEXT NOT NULL,start INTEGER NOT NULL,finish INTEGER NOT NULL,all_at INTEGER,
            PRIMARY KEY(peer,number));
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
CREATE INDEX materials_item ON materials(package_id,item_id,id);
CREATE INDEX materials_exact ON materials(exact_identity,id);
CREATE INDEX materials_capture ON materials(capture_identity,id);
CREATE INDEX materials_source ON materials(source_id,id);
CREATE INDEX material_removals_kept ON material_removals(removed_at) WHERE content IS NOT NULL;
CREATE INDEX material_assets_media ON material_assets(media_id,material_id);
CREATE INDEX review_encounter_work ON review_encounters(session_id,work_id);
CREATE INDEX review_work_material ON review_work(material_id,session_id);
CREATE INDEX documents_recent ON documents(touched DESC,id);
CREATE UNIQUE INDEX ocr_single_admission ON ocr_jobs(state) WHERE state='pending';
CREATE INDEX document_pages_resource ON document_pages(source_id,resource_id);
CREATE UNIQUE INDEX conversation_one_active ON conversation_generations(conversation_id) WHERE active=1;
CREATE INDEX listed_items_label ON listed_items(package_id,sort_label,item_id);
CREATE INDEX listed_items_kind ON listed_items(package_id,item_kind,item_id);
CREATE INDEX collection_scopes_membership ON collection_scopes(package_id,scope_id,item_id);
CREATE INDEX collection_levels_membership ON collection_levels(package_id,scale_id,level,item_id);
CREATE INDEX review_work_media ON review_work(media_id);
CREATE INDEX material_bulk_selection ON material_bulk_jobs(selection_id,retained);
CREATE INDEX material_proposals_scope ON material_proposals(package_id,pending,id);
CREATE INDEX material_proposals_pending ON material_proposals(pending,id);
CREATE INDEX review_encounter_open ON review_encounters(asked_at) WHERE revealed_at IS NULL;
CREATE INDEX review_collection_selection
            ON review_collection_scopes(selection_id);
CREATE INDEX anki_notes_layout ON anki_notes(kind,deck);
CREATE INDEX anki_cards_note ON anki_cards(note,ord);
CREATE INDEX exchange_origins_material ON exchange_origins(material_id,origin);
CREATE UNIQUE INDEX external_memberships_remote ON external_memberships(provider_id,remote_id);
CREATE INDEX decision_unfinished_sessions ON review_sessions(touched DESC,id)
            WHERE is_open=1;
CREATE INDEX device_journal_target ON device_journal(target, clock, command_id) WHERE target IS NOT NULL;
CREATE INDEX device_journal_clock ON device_journal(clock);
CREATE INDEX managed_scope ON managed_attempts(material);
CREATE INDEX managed_queue ON managed_outbox(material);
CREATE INDEX review_encounter_answer ON review_encounters(answer);
CREATE INDEX listed_ability_link ON listed_abilities(link);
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
CREATE TRIGGER collection_plan_insert AFTER INSERT ON plan_goals
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_plan_update AFTER UPDATE ON plan_goals
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER collection_plan_delete AFTER DELETE ON plan_goals
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER item_list_insert AFTER INSERT ON item_lists
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER item_list_update AFTER UPDATE ON item_lists
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
CREATE TRIGGER item_list_delete AFTER DELETE ON item_lists
            BEGIN UPDATE collection_revision SET revision=revision+1 WHERE id=1; END;
INSERT INTO conversation_provider VALUES(1,'{"revision":0,"endpoint":"","model":"","sessionCredentialReady":false}');
INSERT INTO view_preferences(id,revision) VALUES(1,0);
INSERT INTO collection_revision VALUES(1,0);
INSERT INTO speech_provider VALUES(1,'{"revision":0,"endpoint":"","synthesisModel":"","transcriptionModel":"","voice":"","sessionCredentialReady":false}');
INSERT INTO anki_settings VALUES(1,'{"revision":0,"endpoint":"","deck":"","noteType":""}');
