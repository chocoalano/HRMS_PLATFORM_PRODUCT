<script setup lang="ts">
import { DicesIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { randomSecret } from '../schemas/labels';
import type { SavedSecret, SecretMode, SecretRules } from '../types';

/**
 * The secret that signs a subscription, as it is typed: itself, which is sealed and never shown again, or
 * the name of a variable of the process, which is shown by name. A secret that is saved is only said to be.
 */
const props = defineProps<{
    id: string;
    rules: SecretRules;
    /** How the secret is kept now, when there is one. */
    saved?: SavedSecret | null;
    /** The secret is being replaced, and the old one keeps signing beside it for a day. */
    rotating?: boolean;
    error?: string;
}>();

const mode = defineModel<SecretMode>('mode', { default: 'sealed' });
const text = defineModel<string>({ default: '' });

const sealed = computed(() => mode.value === 'sealed');
const hint = computed(() =>
    sealed.value
        ? `Rahasia menandatangani setiap pengiriman, paling sedikit ${props.rules.min_length} karakter, dan tersimpan terenkripsi.`
        : `Nama variabel harus berawalan ${props.rules.env_prefix}. Isinya dibaca dari lingkungan server saat mengirim, jadi menggantinya tidak perlu menyimpan ulang.`,
);

function choose(value: unknown) {
    mode.value = value === 'env' ? 'env' : 'sealed';
    text.value = '';
}
</script>

<template>
    <div class="flex flex-col gap-3" data-tour="rahasia">
        <p v-if="saved" class="rounded-md border bg-muted/40 p-3 text-sm">
            <template v-if="saved.kind === 'env'">
                Rahasia dibaca dari variabel lingkungan
                <code class="rounded bg-muted px-1 py-0.5 font-mono text-xs">{{ saved.reference }}</code>.
            </template>
            <template v-else> Rahasia tersimpan terenkripsi dan tidak ditampilkan lagi setelah disimpan. </template>
        </p>

        <RadioGroup
            :model-value="mode"
            :aria-label="`Cara menyimpan rahasia`"
            class="gap-2"
            @update:model-value="choose"
        >
            <div class="flex items-center gap-2">
                <RadioGroupItem :id="`${id}-sealed`" value="sealed" />
                <Label :for="`${id}-sealed`" class="font-normal">Simpan rahasia terenkripsi</Label>
            </div>
            <div class="flex items-center gap-2">
                <RadioGroupItem :id="`${id}-env`" value="env" />
                <Label :for="`${id}-env`" class="font-normal">Pakai variabel lingkungan</Label>
            </div>
        </RadioGroup>

        <FormField
            :id="id"
            v-slot="field"
            :label="sealed ? (rotating ? 'Rahasia baru' : 'Rahasia penandatangan') : 'Nama variabel'"
            :hint="hint"
            :error="error"
            required
        >
            <div class="flex gap-2">
                <span
                    v-if="!sealed"
                    class="inline-flex items-center rounded-md border bg-muted px-3 font-mono text-sm text-muted-foreground"
                    >env:</span
                >
                <Input
                    :id="id"
                    v-model="text"
                    :type="sealed ? 'password' : 'text'"
                    :autocomplete="sealed ? 'new-password' : 'off'"
                    :maxlength="rules.max_length"
                    :placeholder="sealed ? undefined : `${rules.env_prefix}ERP`"
                    spellcheck="false"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
                <Button v-if="sealed" type="button" variant="outline" @click="text = randomSecret()">
                    <DicesIcon aria-hidden="true" />
                    Buat acak
                </Button>
            </div>
        </FormField>
        <p v-if="rotating" class="text-sm text-muted-foreground">
            Rahasia lama tetap ikut menandatangani selama 24 jam setelah diputar (header
            <code class="font-mono text-xs">x-hrms-signature-previous</code>), supaya penerima sempat berganti.
        </p>
    </div>
</template>
