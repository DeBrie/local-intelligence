module.exports = {
  testEnvironment: 'node',
  globals: { __DEV__: true },
  testMatch: ['<rootDir>/src/**/*.test.ts'],
  modulePathIgnorePatterns: ['<rootDir>/lib/'],
  moduleNameMapper: {
    '^@local-intelligence/core/(.*)$': '<rootDir>/../core/src/$1',
    '^@local-intelligence/(.*)$': '<rootDir>/../$1/src',
  },
  transform: {
    '^.+\\.tsx?$': [
      'ts-jest',
      { tsconfig: '<rootDir>/../../tsconfig.jest.json' },
    ],
  },
};
