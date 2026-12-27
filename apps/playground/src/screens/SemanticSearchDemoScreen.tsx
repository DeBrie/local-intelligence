import { Demo, s } from '../demos/ui';
import React, { useState } from 'react';
import {
    View,
    Text,
    StyleSheet,
    ScrollView,
    TextInput,
    TouchableOpacity,
    ActivityIndicator,
    Alert,
} from 'react-native';
import {
    initialize,
    generateEmbedding,
    generateEmbeddingBatch,
    getModelStatus,
} from '@local-intelligence/semantic-search';

interface SearchResult {
    id: string;
    text: string;
    similarity: number;
}

interface DocumentWithEmbedding {
    id: string;
    text: string;
    embedding: number[];
}

function cosineSimilarity(a: number[], b: number[]): number {
    let dotProduct = 0;
    let normA = 0;
    let normB = 0;
    for (let i = 0; i < a.length; i++) {
        dotProduct += a[i] * b[i];
        normA += a[i] * a[i];
        normB += b[i] * b[i];
    }
    return dotProduct / (Math.sqrt(normA) * Math.sqrt(normB));
}

const SAMPLE_DOCUMENTS = [
    { id: '1', text: 'React Native is a framework for building mobile apps using JavaScript and React.' },
    { id: '2', text: 'Machine learning enables computers to learn from data without explicit programming.' },
    { id: '3', text: 'TypeScript adds static typing to JavaScript for better developer experience.' },
    { id: '4', text: 'Neural networks are inspired by the structure of the human brain.' },
    { id: '5', text: 'Swift is Apple\'s programming language for iOS and macOS development.' },
    { id: '6', text: 'Kotlin is the preferred language for Android app development.' },
    { id: '7', text: 'Vector databases store embeddings for semantic similarity search.' },
    { id: '8', text: 'SQLite is a lightweight embedded database used in mobile applications.' },
];

const SAMPLE_QUERIES = [
    'How do I build mobile apps?',
    'What is artificial intelligence?',
    'Tell me about programming languages',
    'How does semantic search work?',
];

export function SemanticSearchDemoScreen() {
    const [queryText, setQueryText] = useState(SAMPLE_QUERIES[0]);
    const [indexedCount, setIndexedCount] = useState(0);
    const [isInitialized, setIsInitialized] = useState(false);
    const [isLoading, setIsLoading] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [results, setResults] = useState<SearchResult[]>([]);
    const [indexedDocs, setIndexedDocs] = useState<DocumentWithEmbedding[]>([]);
    const [embeddingDimensions, setEmbeddingDimensions] = useState(0);
    const [modelStatus, setModelStatus] = useState<string>('unknown');

    const checkModelStatus = async () => {
        try {
            const status = await getModelStatus();
            setModelStatus(status.status);
        } catch {
            setModelStatus('unknown');
        }
    };

    const handleInitialize = async () => {
        setIsLoading(true);
        setError(null);
        try {
            if (!await initialize()) throw new Error('Embedding model unavailable');
            setIsInitialized(true);
            await checkModelStatus();
            Alert.alert('Success', 'Embedding model initialized (in-memory search)');
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Failed to initialize');
            Alert.alert('Error', err instanceof Error ? err.message : 'Failed to initialize');
        } finally {
            setIsLoading(false);
        }
    };

    const handleIndexDocuments = async () => {
        if (!isInitialized) {
            Alert.alert('Error', 'Please initialize first');
            return;
        }

        setIsLoading(true);
        setError(null);
        try {
            const texts = SAMPLE_DOCUMENTS.map(d => d.text);
            const batchResult = await generateEmbeddingBatch(texts);

            const docsWithEmbeddings: DocumentWithEmbedding[] = SAMPLE_DOCUMENTS.map((doc, i) => ({
                id: doc.id,
                text: doc.text,
                embedding: batchResult.embeddings[i].embedding,
            }));

            setIndexedDocs(docsWithEmbeddings);
            setIndexedCount(docsWithEmbeddings.length);
            setEmbeddingDimensions(batchResult.embeddings[0]?.embedding.length ?? 0);

            Alert.alert('Success', `Indexed ${docsWithEmbeddings.length} documents (${batchResult.totalProcessingTimeMs.toFixed(0)}ms)`);
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Failed to index documents');
            Alert.alert('Error', err instanceof Error ? err.message : 'Failed to index documents');
        } finally {
            setIsLoading(false);
        }
    };

    const handleSearch = async () => {
        if (!queryText.trim()) {
            Alert.alert('Error', 'Please enter a search query');
            return;
        }

        if (indexedDocs.length === 0) {
            Alert.alert('Error', 'Please index documents first');
            return;
        }

        setIsLoading(true);
        setError(null);
        try {
            const queryResult = await generateEmbedding(queryText);

            // Calculate cosine similarity with all documents
            const searchResults: SearchResult[] = indexedDocs.map(doc => ({
                id: doc.id,
                text: doc.text,
                similarity: cosineSimilarity(queryResult.embedding, doc.embedding),
            }));

            // Sort by similarity descending
            searchResults.sort((a, b) => b.similarity - a.similarity);

            setResults(searchResults.slice(0, 5));

            if (searchResults.length === 0) {
                Alert.alert('Info', 'No matching results found');
            }
        } catch (err) {
            const errorMsg = err instanceof Error ? err.message : 'Search failed';
            Alert.alert('Search Error', errorMsg);
            setError(errorMsg);
        } finally {
            setIsLoading(false);
        }
    };

    const handleClear = () => {
        setIndexedDocs([]);
        setIndexedCount(0);
        setResults([]);
        setEmbeddingDimensions(0);
        Alert.alert('Success', 'Index cleared');
    };

    const loadSampleQuery = (index: number) => {
        setQueryText(SAMPLE_QUERIES[index]);
        setResults([]);
    };

    const getSimilarityColor = (similarity: number): string => {
        if (similarity >= 0.7) return '#17725b';
        if (similarity >= 0.4) return '#935400';
        return '#b13545';
    };

    return (
        <Demo icon="search" model="Semantic search" detail="Apple NLEmbedding on iOS · MiniLM on Android">

            {/* Status */}
            <View style={styles.statusCard}>
                <View style={styles.statusRow}>
                    <Text style={styles.statusLabel}>Status:</Text>
                    <View
                        style={[
                            styles.statusBadge,
                            { backgroundColor: isInitialized ? '#17725b' : '#935400' },
                        ]}
                    >
                        <Text style={styles.statusBadgeText}>
                            {isInitialized ? 'Ready' : 'Not Initialized'}
                        </Text>
                    </View>
                </View>
                {isInitialized && (
                    <>
                        <View style={styles.statusRow}>
                            <Text style={styles.statusLabel}>Model:</Text>
                            <View
                                style={[
                                    styles.statusBadge,
                                    { backgroundColor: modelStatus === 'ready' ? '#17725b' : '#935400' },
                                ]}
                            >
                                <Text style={styles.statusBadgeText}>
                                    {modelStatus === 'ready' ? 'Ready' : 'Downloading...'}
                                </Text>
                            </View>
                        </View>
                        <View style={styles.statusRow}>
                            <Text style={styles.statusLabel}>Indexed Documents:</Text>
                            <Text style={styles.statusValue}>{indexedCount}</Text>
                        </View>
                    </>
                )}
            </View>

            {/* Initialize */}
            {!isInitialized && (
                <View style={styles.buttonContainer}>
                    <TouchableOpacity
                        style={[styles.button, styles.initButton]}
                        onPress={handleInitialize}
                        disabled={isLoading}
                    >
                        <Text style={styles.buttonText}>Initialize</Text>
                    </TouchableOpacity>
                </View>
            )}

            {/* Index Documents */}
            {isInitialized && indexedCount === 0 && (
                <View style={styles.section}>
                    <Text style={styles.sectionTitle}>Sample Documents</Text>
                    <View style={styles.documentsPreview}>
                        {SAMPLE_DOCUMENTS.slice(0, 3).map((doc) => (
                            <Text key={doc.id} style={styles.documentPreview} numberOfLines={2}>
                                {doc.text}
                            </Text>
                        ))}
                        <Text style={styles.moreText}>
                            ...and {SAMPLE_DOCUMENTS.length - 3} more
                        </Text>
                    </View>
                    <TouchableOpacity
                        style={[styles.button, styles.indexButton]}
                        onPress={handleIndexDocuments}
                        disabled={isLoading}
                    >
                        <Text style={styles.buttonText}>Index {SAMPLE_DOCUMENTS.length} Documents</Text>
                    </TouchableOpacity>
                </View>
            )}

            {/* Search */}
            {isInitialized && indexedCount > 0 && (
                <>
                    <View style={styles.section}>
                        <Text style={styles.sectionTitle}>Sample Queries</Text>
                        <ScrollView horizontal showsHorizontalScrollIndicator={false}>
                            {SAMPLE_QUERIES.map((q, index) => (
                                <TouchableOpacity
                                    key={index}
                                    style={styles.sampleButton}
                                    onPress={() => loadSampleQuery(index)}
                                >
                                    <Text style={styles.sampleButtonText} numberOfLines={1}>
                                        {q.substring(0, 20)}...
                                    </Text>
                                </TouchableOpacity>
                            ))}
                        </ScrollView>
                    </View>

                    <View style={styles.section}>
                        <Text style={styles.sectionTitle}>Search Query</Text>
                        <TextInput
                            style={styles.textInput}
                            value={queryText}
                            onChangeText={setQueryText}
                            placeholder="Enter your search query..."
                            placeholderTextColor="#999"
                            multiline
                        />
                    </View>

                    <View style={styles.buttonRow}>
                        <TouchableOpacity
                            style={[styles.button, styles.searchButton]}
                            onPress={handleSearch}
                            disabled={isLoading}
                        >
                            <Text style={styles.buttonText}>Search</Text>
                        </TouchableOpacity>
                        <TouchableOpacity
                            style={[styles.button, styles.clearButton]}
                            onPress={handleClear}
                            disabled={isLoading}
                        >
                            <Text style={styles.buttonText}>Clear</Text>
                        </TouchableOpacity>
                    </View>
                </>
            )}

            {isLoading && (
                <View style={styles.loadingContainer}>
                    <ActivityIndicator size="large" color="#5146cf" />
                    <Text style={styles.loadingText}>Processing...</Text>
                </View>
            )}

            {error && (
                <View style={styles.errorCard}>
                    <Text style={styles.errorText}>{error}</Text>
                </View>
            )}

            {/* Embedding Info */}
            {embeddingDimensions > 0 && (
                <View style={styles.section}>
                    <Text style={styles.sectionTitle}>Embedding Info</Text>
                    <View style={styles.embeddingCard}>
                        <Text style={styles.embeddingInfo}>
                            Storage: In-Memory
                        </Text>
                        <Text style={styles.embeddingInfo}>
                            Embedding Dimensions: {embeddingDimensions}
                        </Text>
                        <Text style={styles.embeddingInfo}>
                            Documents: {indexedCount}
                        </Text>
                    </View>
                </View>
            )}

            {/* Results */}
            {results.length > 0 && (
                <View style={styles.section}>
                    <Text style={styles.sectionTitle}>Search Results</Text>
                    {results.map((result, index) => (
                        <View key={result.id} style={styles.resultCard}>
                            <View style={styles.resultHeader}>
                                <Text style={styles.resultRank}>#{index + 1}</Text>
                                <View
                                    style={[
                                        styles.similarityBadge,
                                        { backgroundColor: getSimilarityColor(result.similarity) },
                                    ]}
                                >
                                    <Text style={styles.similarityText}>
                                        {(result.similarity * 100).toFixed(1)}%
                                    </Text>
                                </View>
                            </View>
                            <Text style={styles.resultText}>{result.text}</Text>
                        </View>
                    ))}
                </View>
            )}

            <View style={styles.footer} />
        </Demo>
    );
}

const styles = StyleSheet.create({
    statusCard: s.card,
    statusRow: {
        flexDirection: 'row',
        alignItems: 'center',
        justifyContent: 'space-between',
        marginBottom: 8,
    },
    statusLabel: {
        fontSize: 16,
        fontWeight: '600',
        color: '#333',
    },
    statusValue: {
        fontSize: 16,
        fontWeight: '600',
        color: '#5146cf',
    },
    statusBadge: {
        paddingHorizontal: 12,
        paddingVertical: 6,
        borderRadius: 16,
    },
    statusBadgeText: {
        color: '#FFF',
        fontWeight: '600',
        fontSize: 12,
    },
    section: { gap: 10 },
    sectionTitle: s.label,
    documentsPreview: s.card,
    documentPreview: {
        fontSize: 14,
        color: '#666',
        marginBottom: 8,
        fontStyle: 'italic',
    },
    moreText: {
        fontSize: 12,
        color: '#999',
        textAlign: 'center',
    },
    sampleButton: { ...s.chip, marginRight: 8 },
    sampleButtonText: s.link,
    textInput: { ...s.field, borderWidth: 1, borderColor: "#e1e3ee", backgroundColor:"#fff" },
    buttonContainer: {gap: 10},
    buttonRow: {flexDirection:"row", gap:10, flexWrap:"wrap"},
    button: {...s.button, flex: 1, minWidth: 90, paddingHorizontal: 8},
    initButton: {
        backgroundColor: '#5146cf',
    },
    indexButton: {
        backgroundColor: '#17725b',
    },
    searchButton: {backgroundColor:s.button.backgroundColor},
    clearButton: {
        backgroundColor: '#514e71',
    },
    buttonText: {...s.buttonText, textAlign:"center"},
    loadingContainer: {
        alignItems: 'center',
        padding: 20,
    },
    loadingText: {
        marginTop: 8,
        color: '#666',
    },
    errorCard: {
        backgroundColor: '#FFEBEE',
        marginHorizontal: 16,
        marginBottom: 16,
        padding: 16,
        borderRadius: 12,
        borderLeftWidth: 4,
        borderLeftColor: '#b13545',
    },
    errorText: {
        color: '#C62828',
    },
    resultCard: {...s.card, marginBottom: 8, gap: 6},
    resultHeader: {
        flexDirection: 'row',
        alignItems: 'center',
        marginBottom: 8,
    },
    resultRank: {
        fontSize: 16,
        fontWeight: 'bold',
        color: '#5146cf',
        marginRight: 12,
    },
    similarityBadge: {
        paddingHorizontal: 10,
        paddingVertical: 4,
        borderRadius: 12,
    },
    similarityText: {
        color: '#FFF',
        fontSize: 12,
        fontWeight: '600',
    },
    resultText: {
        fontSize: 14,
        color: '#333',
        lineHeight: 20,
    },
    footer: {
        height: 40,
    },
    embeddingCard: {
        backgroundColor: '#FFF',
        padding: 16,
        borderRadius: 12,
    },
    embeddingInfo: {
        fontSize: 14,
        color: '#666',
        marginBottom: 4,
    },
});
