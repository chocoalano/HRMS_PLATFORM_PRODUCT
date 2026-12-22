<script setup lang="ts">
import { LockIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { performanceRoutes } from '../../api/performance';
import { useActionItems, useMeetingContent, useMeetingStatus, usePrivateNote } from '../../composables/useMeetings';
import { actionStatusLabels, meetingDay, meetingStatusLabels } from '../../schemas/performance';
import type { ActionItem, Meeting } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    today: string;
    meeting: Meeting;
    actions: ActionItem[];
    /** `null` for the report: there is no private note for them, not even an empty one. */
    private_notes: string | null;
}>();

const content = useMeetingContent(props.tenant, () => props.meeting);
const { form, error, errorOf } = content;
const note = usePrivateNote(props.tenant, props.meeting.id, props.private_notes ?? '');
const status = useMeetingStatus(props.tenant, props.meeting.id);
const { cancelling } = status;
const items = useActionItems(props.tenant, props.meeting.id);

const other = computed(() => (props.meeting.side === 'manager' ? props.meeting.report : props.meeting.manager));
const owners = computed(() =>
    [props.meeting.report, props.meeting.manager].map((one) => ({ value: String(one.id), label: one.name })),
);

const guide = {
    id: 'performance-meeting',
    tour: [
        { target: 'status', title: 'Status', text: 'Tandai sudah berlangsung atau batalkan.' },
        { target: 'catatan', title: 'Agenda dan catatan', text: 'Ditulis dan dibaca kalian berdua.' },
        { target: 'pribadi', title: 'Catatan pribadi', text: 'Hanya Anda yang bisa membacanya.' },
        { target: 'tugas', title: 'Action item', text: 'Siapa mengerjakan apa, sampai kapan.' },
    ],
    steps: [
        'Tulis agenda sebelum bertemu dan catatan sesudahnya, lalu simpan.',
        'Tambahkan action item beserta pemilik dan tenggatnya.',
        'Pertemuan ini hanya dilihat kalian berdua.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="`1-on-1 dengan ${other.name}`"
        :description="meetingDay(meeting.scheduled_on, meeting.scheduled_time)"
        :back="{ href: performanceRoutes.meetings, label: 'Semua pertemuan' }"
    />

    <div class="flex min-w-0 flex-col gap-6">
        <div data-tour="status" class="flex flex-wrap items-center gap-2">
            <Badge :variant="meeting.status === 'held' ? 'default' : 'secondary'">
                {{ meetingStatusLabels[meeting.status] }}
            </Badge>
            <Button
                v-if="meeting.status === 'planned'"
                size="sm"
                :disabled="status.busy.value"
                @click="status.mark('held')"
            >
                Tandai sudah berlangsung
            </Button>
            <Button
                v-if="meeting.status !== 'planned'"
                size="sm"
                variant="outline"
                :disabled="status.busy.value"
                @click="status.mark('planned')"
            >
                Jadikan terjadwal
            </Button>
            <Button
                v-if="meeting.status !== 'cancelled'"
                size="sm"
                variant="ghost"
                :disabled="status.busy.value"
                @click="cancelling = true"
            >
                Batalkan pertemuan
            </Button>
        </div>
        <ConfirmDialog
            v-model:open="cancelling"
            title="Batalkan pertemuan?"
            :description="`${other.name} diberi tahu. Catatannya tetap tersimpan.`"
            confirm-label="Batalkan pertemuan"
            destructive
            :processing="status.busy.value"
            @confirm="status.mark('cancelled')"
        />

        <Notice v-if="!meeting.paired">
            Garis atasan sudah berubah, sehingga pertemuan ini tinggal dibaca. Status action item masih bisa diubah.
        </Notice>
        <Notice v-else-if="meeting.status === 'cancelled'">
            Pertemuan ini dibatalkan. Jadikan terjadwal lagi untuk mengisinya.
        </Notice>

        <Card data-tour="catatan">
            <CardHeader class="flex flex-col gap-1">
                <h2 class="text-base font-medium">Agenda dan catatan bersama</h2>
                <p class="text-sm text-muted-foreground">Dibaca Anda dan {{ other.name }}.</p>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="content.save">
                    <Notice v-if="error" tone="danger">{{ error }}</Notice>
                    <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                        <FormField id="meeting-day" v-slot="field" label="Tanggal" :error="errorOf('scheduled_on')">
                            <DatePicker
                                id="meeting-day"
                                v-model="form.scheduled_on"
                                :disabled="!meeting.writable"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="meeting-time" v-slot="field" label="Jam" :error="errorOf('scheduled_time')">
                            <Input
                                id="meeting-time"
                                v-model="form.scheduled_time"
                                maxlength="5"
                                placeholder="mis. 09:30"
                                :disabled="!meeting.writable"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField id="meeting-agenda" v-slot="field" label="Agenda">
                        <Textarea
                            id="meeting-agenda"
                            v-model="form.agenda"
                            rows="4"
                            maxlength="2000"
                            :disabled="!meeting.writable"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="meeting-notes" v-slot="field" label="Catatan bersama">
                        <Textarea
                            id="meeting-notes"
                            v-model="form.shared_notes"
                            rows="6"
                            maxlength="5000"
                            :disabled="!meeting.writable"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div v-if="meeting.writable" class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                            <Spinner v-if="form.processing" />
                            Simpan catatan
                        </Button>
                        <Button v-if="error" type="button" variant="ghost" @click="content.reload">
                            Muat versi terbaru
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

        <Card v-if="private_notes !== null" data-tour="pribadi">
            <CardHeader class="flex flex-col gap-1">
                <h2 class="flex items-center gap-2 text-base font-medium">
                    <LockIcon class="size-4" aria-hidden="true" />
                    Catatan pribadi
                </h2>
                <p class="text-sm text-muted-foreground">
                    Hanya Anda. {{ meeting.report.name }}, HR, dan atasan lain tidak bisa membacanya.
                </p>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex min-w-0 flex-col items-start gap-3" @submit.prevent="note.save">
                    <Textarea
                        v-model="note.form.private_notes"
                        rows="4"
                        maxlength="5000"
                        aria-label="Catatan pribadi"
                        :aria-invalid="Boolean(note.error.value) || undefined"
                    />
                    <p v-if="note.error.value" class="text-sm text-destructive">{{ note.error.value }}</p>
                    <Button
                        type="submit"
                        variant="outline"
                        :disabled="note.form.processing"
                        :aria-busy="note.form.processing"
                    >
                        <Spinner v-if="note.form.processing" />
                        Simpan catatan pribadi
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="tugas">
            <CardHeader><h2 class="text-base font-medium">Action item</h2></CardHeader>
            <CardContent class="flex min-w-0 flex-col gap-4">
                <p v-if="!actions.length" class="text-sm text-muted-foreground" role="status">Belum ada action item.</p>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in actions"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-3"
                    >
                        <span class="min-w-0 break-words">
                            <span :class="one.status === 'open' ? 'font-medium' : 'text-muted-foreground line-through'">
                                {{ one.title }}
                            </span>
                            <span class="block text-sm text-muted-foreground">
                                {{ one.owner }} - tenggat {{ formatDate(one.due_on) }}
                            </span>
                        </span>
                        <span class="flex flex-wrap items-center gap-2">
                            <Badge :variant="one.overdue ? 'destructive' : 'secondary'">
                                {{ one.overdue ? 'Lewat tenggat' : actionStatusLabels[one.status] }}
                            </Badge>
                            <Button
                                size="sm"
                                :variant="one.status === 'open' ? 'default' : 'outline'"
                                :disabled="items.busy.value"
                                :aria-label="`${one.status === 'open' ? 'Selesaikan' : 'Buka lagi'} ${one.title}`"
                                @click="items.mark(one.id, one.status === 'open' ? 'done' : 'open')"
                            >
                                {{ one.status === 'open' ? 'Selesai' : 'Buka lagi' }}
                            </Button>
                            <template v-if="one.status === 'open'">
                                <Button
                                    v-if="meeting.writable"
                                    size="sm"
                                    variant="ghost"
                                    :aria-label="`Ubah ${one.title}`"
                                    @click="items.edit(one)"
                                >
                                    Ubah
                                </Button>
                                <Button
                                    size="sm"
                                    variant="ghost"
                                    :disabled="items.busy.value"
                                    :aria-label="`Batalkan ${one.title}`"
                                    @click="items.mark(one.id, 'cancelled')"
                                >
                                    Batalkan
                                </Button>
                            </template>
                        </span>
                    </li>
                </ul>

                <form
                    v-if="meeting.writable"
                    novalidate
                    class="flex min-w-0 flex-col gap-3 rounded-lg border p-3"
                    @submit.prevent="items.save"
                >
                    <FormField
                        id="action-text"
                        v-slot="field"
                        :label="items.editing.value === null ? 'Action item baru' : 'Ubah action item'"
                        :error="items.errorOf('action_text')"
                    >
                        <Input
                            id="action-text"
                            v-model="items.form.action_text"
                            maxlength="200"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <FormField
                            id="action-owner"
                            v-slot="field"
                            label="Pemilik"
                            :error="items.errorOf('owner_employee_id')"
                        >
                            <OptionSelect
                                id="action-owner"
                                v-model="items.form.owner_employee_id"
                                class="w-full"
                                :options="owners"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="action-due" v-slot="field" label="Tenggat" :error="items.errorOf('due_on')">
                            <DatePicker
                                id="action-due"
                                v-model="items.form.due_on"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="items.form.processing" :aria-busy="items.form.processing">
                            <Spinner v-if="items.form.processing" />
                            {{ items.editing.value === null ? 'Tambah' : 'Simpan' }}
                        </Button>
                        <Button v-if="items.editing.value !== null" type="button" variant="ghost" @click="items.clear">
                            Batal mengubah
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>
    </div>
</template>
