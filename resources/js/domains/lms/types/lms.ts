export type LessonKind = 'video' | 'pdf' | 'presentation' | 'link' | 'text';

export type FileLessonKind = 'video' | 'pdf' | 'presentation';

/** The most bytes a lesson's file may have, as the server enforces it. */
export type Limits = Record<FileLessonKind, number>;

export interface CourseRow {
    id: number;
    title: string;
    version: number;
    has_draft: boolean;
    published: boolean;
    archived: boolean;
    mandatory: boolean;
    due_days: number | null;
    enrolled: number;
    completed: number;
}

export interface Lesson {
    id: number;
    kind: LessonKind;
    title: string;
    body: string | null;
    url: string | null;
    file: { name: string; size: number } | null;
}

export interface Chapter {
    id: number;
    title: string;
    lessons: Lesson[];
}

export interface Version {
    number: number;
    title: string;
    description: string;
    chapters: Chapter[];
}

export type QuestionKind = 'choice' | 'boolean';

/** A question with its key: only ever sent to whoever keeps learning. */
export interface Question {
    id: number;
    kind: QuestionKind;
    topic: string;
    question: string;
    options: string[];
    correct: number;
    archived: boolean;
}

export interface CourseQuiz {
    pass_score: number;
    time_limit_minutes: number | null;
    max_attempts: number;
    draw: number | null;
    question_ids: number[];
    /** The published copies; empty for a draft. */
    questions: Question[];
}

export interface Course {
    id: number;
    mandatory: boolean;
    due_days: number | null;
    certificate: boolean;
    validity_months: number | null;
    renew_days: number;
    draft_quiz: CourseQuiz | null;
    published_quiz: CourseQuiz | null;
    archived: boolean;
    published_number: number | null;
    draft: Version | null;
    published: Version | null;
    versions: { number: number; status: 'draft' | 'published'; published_on: string | null }[];
}

export type RuleKind = 'department' | 'branch' | 'position' | 'new_hire';

export interface Rule {
    id: number;
    kind: RuleKind;
    value: string;
    joined_since: string | null;
}

export type Standing = 'not_started' | 'in_progress' | 'done' | 'overdue';

export interface QuizStanding {
    used: number;
    allowed: number;
    /** The best score in percent. */
    best: number | null;
    passed: boolean;
    exhausted: boolean;
}

export interface Enrollee {
    id: number;
    name: string;
    number: string;
    department: string | null;
    left: boolean;
    version: number;
    source: 'manual' | 'renewal' | RuleKind;
    assigned_on: string;
    due_on: string | null;
    completed_on: string | null;
    status: Standing;
    done: number;
    total: number;
    seconds: number;
    round: number;
    quiz: QuizStanding | null;
    certificate_id: number | null;
}

export interface PersonOption {
    id: number;
    name: string;
    number: string;
}

export interface LearningRow {
    id: number;
    title: string;
    description: string;
    mandatory: boolean;
    version: number;
    assigned_on: string;
    due_on: string | null;
    completed_on: string | null;
    status: Standing;
    done: number;
    total: number;
    seconds: number;
    round: number;
    /** Assigned again because a certificate was running out. */
    renewal: boolean;
    quiz: QuizStanding | null;
    certificate_id: number | null;
}

export interface OutlineChapter {
    id: number;
    title: string;
    lessons: { id: number; kind: LessonKind; title: string; done: boolean }[];
}

export type OpenLesson = Lesson & { done: boolean; seconds: number };

export interface Player {
    id: number;
    title: string;
    description: string;
    mandatory: boolean;
    due_on: string | null;
    completed_on: string | null;
    chapters: OutlineChapter[];
    lesson: OpenLesson | null;
    quiz: QuizStanding | null;
}

/** A question as a learner is asked it: nothing of which answer is right. */
export interface AskedQuestion {
    item: number;
    kind: QuestionKind;
    question: string;
    options: string[];
}

export interface Sitting {
    enrollment_id: number;
    title: string;
    pass_score: number;
    time_limit_minutes: number | null;
    /** Questions in one attempt. */
    questions: number;
    standing: QuizStanding;
    lessons_done: boolean;
    completed_on: string | null;
    running: {
        id: number;
        number: number;
        remaining_seconds: number | null;
        questions: AskedQuestion[];
    } | null;
    past: { number: number; expired: boolean; percent: number; passed: boolean; on: string }[];
}

export interface CertificateRow {
    id: number;
    serial: string;
    employee_name: string;
    employee_number: string;
    course: string;
    version: number;
    score: number | null;
    issued_on: string;
    expires_on: string | null;
    expired: boolean;
}

export interface Report {
    courses: {
        course_id: number;
        title: string;
        assigned: number;
        completed: number;
        overdue: number;
        rate: number | null;
    }[];
    quizzes: {
        course_id: number;
        title: string;
        takers: number;
        passed: number;
        attempts: number;
        average: number;
        pass_rate: number | null;
    }[];
    people: {
        employee_id: number;
        name: string;
        number: string;
        department: string | null;
        branch: string | null;
        left: boolean;
        assigned: number;
        completed: number;
        overdue: number;
        seconds: number;
    }[];
    departments: {
        department: string | null;
        people: number;
        assigned: number;
        completed: number;
        rate: number | null;
        seconds: number;
        average_seconds: number;
    }[];
    records: {
        enrollment_id: number;
        name: string;
        number: string;
        department: string | null;
        branch: string | null;
        left: boolean;
        course: string;
        version: number;
        round: number;
        status: Standing;
        assigned_on: string;
        due_on: string | null;
        completed_on: string | null;
        score: number | null;
        attempts: number;
        serial: string | null;
        expires_on: string | null;
    }[];
    expiring: {
        certificate_id: number;
        name: string;
        number: string;
        department: string | null;
        course: string;
        issued_on: string;
        expires_on: string;
        days: number;
        reassigned: boolean;
        serial: string | null;
    }[];
}
