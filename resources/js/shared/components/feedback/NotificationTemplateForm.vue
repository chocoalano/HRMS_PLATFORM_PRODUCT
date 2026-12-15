<script setup lang="ts">
import { useForm } from '@inertiajs/vue3';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';

export type Template = { kind: string; important: boolean; subject: string | null; intro: string | null };

/** How one kind of notice is worded. */
const props = defineProps<{ tenant: string; template: Template }>();

const form = useForm({
    tenant: props.tenant,
    important: props.template.important,
    subject: props.template.subject ?? '',
    intro: props.template.intro ?? '',
});
const save = () => form.put(`/notification-templates/${props.template.kind}`, { preserveScroll: true });
</script>

<template>
    <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
        <div class="flex items-center gap-2">
            <Checkbox
                id="templat-penting"
                :model-value="form.important"
                @update:model-value="form.important = $event === true"
            />
            <Label for="templat-penting" class="font-normal">
                Tandai penting: diberi label di aplikasi dan awalan [Penting] di email
            </Label>
        </div>
        <FormField
            id="templat-judul"
            v-slot="{ describedby, invalid }"
            label="Judul email"
            hint="Kosongkan untuk memakai isi pemberitahuan."
            :error="form.errors.subject"
        >
            <Input
                id="templat-judul"
                v-model="form.subject"
                maxlength="200"
                :aria-describedby="describedby"
                :aria-invalid="invalid"
            />
        </FormField>
        <FormField
            id="templat-pembuka"
            v-slot="{ describedby, invalid }"
            label="Kalimat pembuka"
            hint="Opsional. Ditulis sebelum isi pemberitahuan."
            :error="form.errors.intro"
        >
            <Textarea
                id="templat-pembuka"
                v-model="form.intro"
                maxlength="1000"
                :aria-describedby="describedby"
                :aria-invalid="invalid"
            />
        </FormField>
        <Button type="submit" variant="outline" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
            <Spinner v-if="form.processing" />
            Simpan templat
        </Button>
    </form>
</template>
