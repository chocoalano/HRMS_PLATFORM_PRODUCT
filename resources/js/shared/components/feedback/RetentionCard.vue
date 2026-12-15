<script setup lang="ts">
/** How long one kind of old record is kept. Off until someone switches it on. */
import { useForm } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';

const props = defineProps<{
    tenant: string;
    /** Where the choice is saved. */
    action: string;
    title: string;
    /** What is deleted, and what that costs. */
    description: string;
    /** Years count from this, such as "berhenti". */
    since: string;
    years: number | null;
    minimum: number;
}>();

const form = useForm({ tenant: props.tenant, years: props.years?.toString() ?? '' });
const asking = ref(false);
const status = computed(() =>
    props.years ? `Dihapus ${props.years} tahun setelah ${props.since}.` : 'Tidak ada yang dihapus.',
);

function save(years: string | null) {
    form.transform((data) => ({ ...data, years: years ? Number(years) : null })).put(props.action, {
        preserveScroll: true,
        onFinish: () => (asking.value = false),
        onSuccess: () => {
            if (!years) form.years = '';
        },
    });
}
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">{{ title }}</h2>
            <CardDescription>{{ description }}</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p class="text-sm font-medium">{{ status }}</p>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="asking = true">
                <FormField
                    :id="`retention-${since}`"
                    v-slot="field"
                    label="Simpan selama (tahun)"
                    :hint="`Paling sedikit ${minimum} tahun.`"
                    :error="form.errors.years"
                >
                    <Input
                        :id="`retention-${since}`"
                        v-model="form.years"
                        class="sm:w-32"
                        inputmode="numeric"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" variant="outline" :disabled="!form.years || form.processing">
                        {{ years ? 'Ubah' : 'Nyalakan' }}
                    </Button>
                    <Button v-if="years" type="button" variant="ghost" :disabled="form.processing" @click="save(null)">
                        Matikan
                    </Button>
                </div>
            </form>
            <ConfirmDialog
                v-model:open="asking"
                title="Hapus data lama secara otomatis?"
                :description="`Yang sudah lewat ${form.years} tahun dihapus pada jadwal malam berikutnya dan tidak bisa dikembalikan.`"
                confirm-label="Ya, nyalakan"
                :processing="form.processing"
                destructive
                @confirm="save(form.years)"
            />
        </CardContent>
    </Card>
</template>
