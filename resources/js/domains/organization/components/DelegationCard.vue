<script setup lang="ts">
import { CalendarClockIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate } from '@/shared/lib/format';
import { useDelegations } from '../composables/useDelegations';
import { usePeople } from '../composables/usePeople';
import type { Colleague, Delegation } from '../types';

const props = defineProps<{
    tenant: string;
    delegations: Delegation[];
    /** Whom the names belong to. */
    people: Colleague[];
    /** The only manager being arranged for; without one, any can be picked. */
    manager?: number;
    canManage: boolean;
}>();

const { delegationForm, delegate, revocation, revoking, revoke } = useDelegations(props.tenant, props.manager);
const { name, choices } = usePeople(() => props.people);

const managers = computed(() => [{ value: '', label: 'Pilih atasan' }, ...choices.value]);
const delegates = computed(() => [
    { value: '', label: 'Pilih pengganti' },
    ...choices.value.filter((one) => one.value !== delegationForm.manager_id),
]);
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Delegasi persetujuan</h2>
            <p class="text-sm text-muted-foreground">
                Selama atasan berhalangan, persetujuan timnya diteruskan ke penggantinya.
            </p>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Empty v-if="!delegations.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><CalendarClockIcon /></EmptyMedia>
                    <EmptyTitle>Tidak ada delegasi berjalan</EmptyTitle>
                    <EmptyDescription>Delegasi yang berjalan dan yang akan datang tampil di sini.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in delegations" :key="one.id" class="flex flex-wrap items-center gap-2 py-2">
                    <div class="min-w-0 flex-1">
                        <p class="font-medium break-words">{{ name(one.manager_id) }} → {{ name(one.delegate_id) }}</p>
                        <p class="text-sm text-muted-foreground">
                            {{ formatDate(one.starts_on) }} – {{ formatDate(one.ends_on) }}. {{ one.reason }}
                        </p>
                    </div>
                    <ConfirmDialog
                        v-if="canManage"
                        :open="revoking === one.id"
                        title="Cabut delegasi ini?"
                        :description="`Persetujuan tim ${name(one.manager_id)} kembali ke atasannya sendiri.`"
                        confirm-label="Cabut"
                        destructive
                        :processing="revocation.processing"
                        @update:open="revoking = $event ? one.id : null"
                        @confirm="revoke(one.id)"
                    >
                        <template #trigger>
                            <Button variant="outline" size="sm">Cabut</Button>
                        </template>
                    </ConfirmDialog>
                </li>
            </ul>

            <form
                v-if="canManage"
                novalidate
                class="flex flex-col gap-4 rounded-lg border p-4"
                @submit.prevent="delegate"
            >
                <FormField
                    v-if="manager === undefined"
                    id="delegation-manager"
                    v-slot="field"
                    label="Atasan yang berhalangan"
                    :error="delegationForm.errors.manager_id"
                    required
                >
                    <OptionSelect
                        id="delegation-manager"
                        v-model="delegationForm.manager_id"
                        class="w-full"
                        :options="managers"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="delegation-delegate"
                    v-slot="field"
                    label="Pengganti"
                    hint="Pilih yang punya akun agar bisa menyetujui."
                    :error="delegationForm.errors.delegate_id"
                    required
                >
                    <OptionSelect
                        id="delegation-delegate"
                        v-model="delegationForm.delegate_id"
                        class="w-full"
                        :options="delegates"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="delegation-from"
                        v-slot="field"
                        label="Mulai"
                        :error="delegationForm.errors.starts_on"
                        required
                    >
                        <DatePicker
                            id="delegation-from"
                            v-model="delegationForm.starts_on"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="delegation-until"
                        v-slot="field"
                        label="Sampai"
                        :error="delegationForm.errors.ends_on"
                        required
                    >
                        <DatePicker
                            id="delegation-until"
                            v-model="delegationForm.ends_on"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField
                    id="delegation-reason"
                    v-slot="field"
                    label="Alasan"
                    :error="delegationForm.errors.reason"
                    required
                >
                    <Input
                        id="delegation-reason"
                        v-model="delegationForm.reason"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <Button type="submit" class="self-start" :disabled="delegationForm.processing">
                    {{ delegationForm.processing ? 'Menyimpan…' : 'Simpan delegasi' }}
                </Button>
            </form>
        </CardContent>
    </Card>
</template>
