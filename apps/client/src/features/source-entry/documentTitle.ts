import type { DocumentRecord } from '@mlearn/contracts';
import { text, type Said } from '@mlearn/texts';

/** Pictures that were chosen one by one have no name of their own. */
export const documentTitle = ({ title }: Pick<DocumentRecord, 'title'>): Said => title.trim() || text('source.imageCollection');
