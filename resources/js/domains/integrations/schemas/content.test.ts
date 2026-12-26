/** How the masked content of a failed item is read into rows. */
import { describe, expect, it } from 'vite-plus/test';

import { contentRows, HIDDEN } from './content';

describe('the content of a failed item', () => {
    it('is a row for each key the server kept, with what it says, and the withheld ones marked', () => {
        expect(contentRows({ requisition_id: 3, number: 'REQ-3', ids: [4, 5], note: HIDDEN, flag: false })).toEqual([
            { key: 'requisition_id', text: '3', hidden: false },
            { key: 'number', text: 'REQ-3', hidden: false },
            { key: 'ids', text: '4, 5', hidden: false },
            { key: 'note', text: HIDDEN, hidden: true },
            { key: 'flag', text: 'false', hidden: false },
        ]);
    });

    it('is no row at all when nothing was promised, or when the whole of it was withheld', () => {
        expect(contentRows({})).toEqual([]);
        expect(contentRows(HIDDEN)).toEqual([]);
    });
});
